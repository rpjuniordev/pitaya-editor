#!/usr/bin/env python3
"""
Pitaya - protótipo da fase 1 (v2)
MP3 -> stems (Demucs, CPU) -> BPM + grade de batidas + 1º tempo do compasso
-> partes sugeridas -> template.json

Uso:
    python pitaya_proto.py "C:\\Musicas\\minha_musica.mp3" --saida C:\\Pitaya\\biblioteca
Opções:
    --bpm 120          força o BPM (use se a detecção errar por metade/dobro)
    --sem-separar      pula o Demucs (só para testar a análise rapidamente)
    --partes 6         força o número de partes sugeridas
    --reusar-stems     se os stems já existem na pasta, pula o Demucs e refaz só a análise
    --pasta DIR        grava exatamente nesta pasta (o app usa; padrão: <saida>/<slug do título>)

Linhas "[Pitaya:etapa] <ini> <fim> <texto>" e "[Pitaya:pasta] <dir>" são lidas pelo
botão "Preparar música" do app para mostrar o progresso (0-100).
"""
import argparse
import json
import os
import re
import sys
import time
import unicodedata
from pathlib import Path

import tempfile

# Cache do numba (usado pelo librosa) numa pasta sempre gravável. Se o pitaya-env estiver
# numa pasta protegida (ex.: System32), sem isto o script trava tentando gravar lá.
os.environ.setdefault("NUMBA_CACHE_DIR", os.path.join(tempfile.gettempdir(), "pitaya-numba"))

# O separador não precisa contar nada sobre o uso a ninguém.
os.environ.setdefault("HF_HUB_DISABLE_TELEMETRY", "1")

import numpy as np
import soundfile as sf
import librosa
from scipy.stats import theilslopes

SR = 44100
NOMES_FAIXAS = {
    "drums": "Bateria",
    "bass": "Baixo",
    "other": "Outros",
    "vocals": "Voz",
}


def log(msg):
    print(f"[Pitaya] {msg}", flush=True)


def etapa(ini, fim, texto):
    """Marcador de progresso para o app: a etapa vai de ini% a fim% do total."""
    print(f"[Pitaya:etapa] {ini} {fim} {texto}", flush=True)


def slug(texto):
    t = unicodedata.normalize("NFKD", texto).encode("ascii", "ignore").decode()
    t = re.sub(r"[^a-zA-Z0-9]+", "-", t).strip("-").lower()
    return t or "musica"


# ---------------------------------------------------------------- áudio
def carregar_audio(caminho):
    """Retorna array float32 (canais, amostras) em 44100 Hz estéreo."""
    try:
        y, sr = sf.read(str(caminho), dtype="float32", always_2d=True)
        y = y.T
    except Exception:
        log("soundfile não leu o arquivo, tentando via librosa/ffmpeg...")
        y, sr = librosa.load(str(caminho), sr=None, mono=False)
        if y.ndim == 1:
            y = y[None, :]
    if sr != SR:
        y = np.stack([librosa.resample(c, orig_sr=sr, target_sr=SR) for c in y])
    if y.shape[0] == 1:
        y = np.repeat(y, 2, axis=0)
    elif y.shape[0] > 2:
        y = y[:2]
    return y.astype("float32")


# ---------------------------------------------------------- separação
def carregar_modelo(nome="htdemucs"):
    """Usa o modelo que já está no computador, sem internet. Só baixa se ele faltar."""
    from demucs.pretrained import get_model
    try:
        from demucs.hf import get_hf_model
        from huggingface_hub import constants
    except ImportError:  # demucs antigo: ele mesmo guarda o modelo e não consulta a internet
        return get_model(nome)
    antes = constants.HF_HUB_OFFLINE
    constants.HF_HUB_OFFLINE = True
    try:
        return get_hf_model(nome)
    except Exception:  # ainda não baixado, ou cópia incompleta
        log("O modelo de separação não está neste computador. Baixando (só desta vez)...")
    finally:
        constants.HF_HUB_OFFLINE = antes
    return get_model(nome)


def separar_stems(y, pasta_stems):
    """Roda o htdemucs em CPU e grava cada faixa em FLAC. Retorna {id: caminho}."""
    import torch  # import tardio: a análise funciona sem torch
    from demucs.apply import apply_model

    etapa(3, 5, "Carregando o modelo de separação...")
    log("Carregando o modelo htdemucs...")
    modelo = carregar_modelo()
    modelo.eval()

    wav = torch.from_numpy(y)
    ref = wav.mean(0)
    wav = (wav - ref.mean()) / (ref.std() + 1e-8)

    etapa(5, 85, "Separando bateria, baixo, voz e outros (CPU)...")
    log("Separando em CPU (isso leva alguns minutos, a barra mostra o progresso)...")
    t0 = time.time()
    with torch.no_grad():
        fontes = apply_model(
            modelo, wav[None], device="cpu", shifts=0, split=True,
            overlap=0.25, progress=True,
        )[0]
    fontes = fontes * ref.std() + ref.mean()
    log(f"Separação concluída em {time.time() - t0:.0f}s")
    etapa(85, 88, "Gravando os stems em FLAC...")

    pasta_stems.mkdir(parents=True, exist_ok=True)
    caminhos = {}
    for nome, audio in zip(modelo.sources, fontes):
        arr = np.clip(audio.numpy().T, -1.0, 1.0)
        destino = pasta_stems / f"{nome}.flac"
        sf.write(str(destino), arr, SR, subtype="PCM_16")
        caminhos[nome] = destino
    return caminhos


# ------------------------------------------------------ análise rítmica
def analisar_batidas(y_ritmo, bpm_forcado=None):
    """Retorna (bpm, lista de batidas em segundos)."""
    mono = y_ritmo.mean(axis=0)
    # analisa a 22050 Hz: mais rápido e suficiente para o ritmo
    m = librosa.resample(mono, orig_sr=SR, target_sr=22050)
    env = librosa.onset.onset_strength(y=m, sr=22050)
    start_bpm = float(bpm_forcado) if bpm_forcado else 120.0
    tempo, frames = librosa.beat.beat_track(
        onset_envelope=env, sr=22050, start_bpm=start_bpm, tightness=100
    )
    batidas = librosa.frames_to_time(frames, sr=22050)
    if len(batidas) < 4:
        raise RuntimeError("Não consegui detectar batidas nessa música.")
    bpm = float(np.atleast_1d(tempo)[0])
    # BPM mais estável: mediana dos intervalos entre batidas
    bpm_med = float(60.0 / np.median(np.diff(batidas)))
    if abs(bpm_med - bpm) < 4:
        bpm = bpm_med
    duracao_total = len(mono) / SR

    def grade(T, ref):
        """Grade regular de passo T, com a fase alinhada às batidas detectadas."""
        fase = np.angle(np.mean(np.exp(2j * np.pi * ref / T))) / (2 * np.pi) * T
        primeira = fase % T
        return primeira + T * np.arange(int((duracao_total - primeira) / T) + 1)

    if bpm_forcado:
        bpm = float(bpm_forcado)
        batidas = grade(60.0 / bpm, batidas)
    else:
        # ajuste robusto (Theil-Sen): t = t0 + n*T, imune a algumas batidas erradas
        n = np.arange(len(batidas))
        T, t0, _, _ = theilslopes(batidas, n)
        resid = np.abs(batidas - (t0 + T * n))
        if np.percentile(resid, 90) < 0.04:
            # andamento estável: grade regular cobrindo a música inteira
            bpm = 60.0 / T
            batidas = grade(T, batidas)
        else:
            # andamento variável: mantém as batidas detectadas e completa a intro
            bpm = bpm_med
            T = np.median(np.diff(batidas))
            if batidas[0] > T:
                antes = batidas[0] - T * np.arange(1, int(batidas[0] / T) + 1)
                batidas = np.concatenate([antes[::-1], batidas])
    return bpm, batidas


# ------------------------------------------- ajuste fino e 1º tempo
def refinar_fase(batidas, y_ref):
    """Alinha a grade ao ataque real das batidas (mediana do desvio, até 40 ms)."""
    mono = y_ref.mean(axis=0)
    hop = 128
    env = librosa.onset.onset_strength(y=mono, sr=SR, hop_length=hop)
    t = librosa.frames_to_time(np.arange(len(env)), sr=SR, hop_length=hop)
    desv = []
    for b in batidas:
        m = (t > b - 0.05) & (t < b + 0.05)
        if m.any():
            desv.append(t[m][np.argmax(env[m])] - b)
    if not desv:
        return batidas, 0.0
    d = float(np.clip(np.median(desv), -0.04, 0.04))
    if abs(d) < 0.006:
        return batidas, 0.0
    return batidas + d, d


def achar_primeiro_tempo(batidas, y_ref, compasso=4):
    """Descobre qual batida é o '1' do compasso pela energia de grave (bumbo).
    Retorna (indice 0..compasso-1, confianca)."""
    mono = y_ref.mean(axis=0)
    hop = 256
    S = np.abs(librosa.stft(mono, n_fft=2048, hop_length=hop))
    f = librosa.fft_frequencies(sr=SR, n_fft=2048)
    grave = S[(f > 40) & (f < 120)].sum(axis=0)
    t = librosa.frames_to_time(np.arange(len(grave)), sr=SR, hop_length=hop)
    vals = []
    for b in batidas:
        m = (t > b - 0.04) & (t < b + 0.08)
        vals.append(grave[m].max() if m.any() else 0.0)
    vals = np.array(vals)
    medias = np.array([vals[k::compasso].mean() for k in range(compasso)])
    k = int(np.argmax(medias))
    resto = np.delete(medias, k)
    conf = float(medias[k] / (resto.mean() + 1e-9))
    return k, conf


def fim_do_audio(y, limiar_db=-50.0):
    """Instante em que a música realmente termina (antes do silêncio final)."""
    mono = y.mean(axis=0)
    rms = librosa.feature.rms(y=mono, hop_length=1024)[0]
    db = librosa.amplitude_to_db(rms, ref=np.max(rms))
    ativos = np.where(db > limiar_db)[0]
    if len(ativos) == 0:
        return len(mono) / SR
    return float(librosa.frames_to_time(ativos[-1] + 1, sr=SR, hop_length=1024))


# ---------------------------------------------------- partes sugeridas
def sugerir_partes(y, batidas, duracao, idx1, y_bateria=None, n_partes=None,
                   min_compassos=8, max_compassos=24, compasso=4):
    """Sugere as partes em nível de COMPASSO.
    Retorna (partes, compassos_s). Cada parte traz 'confianca' (0-1) da fronteira inicial."""
    import scipy.ndimage as ndi
    from scipy.signal import find_peaks

    # inícios de compasso (a música começa em 0.0 mesmo que o 1º tempo seja depois)
    inicios = list(batidas[idx1::compasso])
    ant = idx1 - compasso
    while ant >= 0:
        inicios.insert(0, batidas[ant]); ant -= compasso
    passo_compasso = float(np.median(np.diff(batidas))) * compasso
    bars = np.array(inicios + [inicios[-1] + passo_compasso])
    nb = len(bars) - 1
    if nb < 12:
        return [{"nome": "Parte 1", "inicio_s": 0.0, "fim_s": round(duracao, 3), "confianca": 1.0}], bars[:-1]

    m22 = librosa.resample(y.mean(axis=0), orig_sr=SR, target_sr=22050)
    hop = 512
    tt = None

    def por_compasso(F, tt):
        out = []
        for a, b in zip(bars[:-1], bars[1:]):
            m = (tt >= a) & (tt < b)
            out.append(F[:, m].mean(axis=1) if m.any() else np.zeros(F.shape[0]))
        return np.array(out).T

    def z(F):
        return (F - F.mean(axis=1, keepdims=True)) / (F.std(axis=1, keepdims=True) + 1e-8)

    chroma = librosa.feature.chroma_cqt(y=m22, sr=22050, hop_length=hop)
    mfcc = librosa.feature.mfcc(y=m22, sr=22050, hop_length=hop, n_mfcc=13)[1:]
    rms = librosa.feature.rms(y=m22, hop_length=hop)
    tt = librosa.frames_to_time(np.arange(chroma.shape[1]), sr=22050, hop_length=hop)
    blocos = [z(por_compasso(chroma, tt)), z(por_compasso(mfcc, tt)),
              3 * z(por_compasso(np.log1p(20 * rms), tt))]
    if y_bateria is not None:
        d22 = librosa.resample(y_bateria.mean(axis=0), orig_sr=SR, target_sr=22050)
        rd = librosa.feature.rms(y=d22, hop_length=hop)
        blocos.append(3 * z(por_compasso(np.log1p(20 * rd), tt)))
    F = np.vstack(blocos)

    # novidade: diferença entre os 4 compassos antes e os 4 depois de cada compasso
    L = 4
    nov = np.zeros(nb)
    for i in range(L, nb - L + 1):
        nov[i] = np.linalg.norm(F[:, i - L:i].mean(axis=1) - F[:, i:i + L].mean(axis=1))
    nov = ndi.gaussian_filter1d(nov, 0.7)
    # degrau compasso a compasso: usado para cravar a fronteira no compasso exato
    degrau = np.zeros(nb)
    degrau[1:] = np.linalg.norm(np.diff(F, axis=1), axis=0)
    degrau = ndi.gaussian_filter1d(degrau, 0.5)

    cand, _ = find_peaks(nov, distance=3, prominence=0.3)
    if len(cand) == 0:
        return [{"nome": "Parte 1", "inicio_s": 0.0, "fim_s": round(duracao, 3), "confianca": 1.0}], bars[:-1]
    nmax = float(nov[cand].max())

    def refinar(p):
        a, b = max(1, p - 2), min(nb - 1, p + 2)
        return int(a + np.argmax(degrau[a:b + 1]))

    aceitas = []

    def livre(p, dist):
        return all(abs(p - q) >= dist for q in aceitas) and p >= dist and (nb - p) >= dist

    ordem = sorted(cand, key=lambda p: -nov[p])
    limite = 0.45 * nmax if n_partes is None else 0.0
    for p in ordem:
        if n_partes is not None and len(aceitas) >= n_partes - 1:
            break
        if nov[p] < limite:
            break
        # a introdução e o final podem ser curtos; o resto respeita o mínimo
        if livre(p, min_compassos) or (nov[p] >= 0.9 * nmax and livre(p, 3)):
            aceitas.append(refinar(p))
    # divide partes muito longas no melhor ponto interno
    if n_partes is None:
        mudou = True
        while mudou:
            mudou = False
            fronteiras = [0] + sorted(aceitas) + [nb]
            for a, b in zip(fronteiras[:-1], fronteiras[1:]):
                if b - a > max_compassos:
                    internos = [p for p in cand if a + min_compassos <= p <= b - min_compassos
                                and nov[p] >= 0.25 * nmax]
                    if internos:
                        melhor = max(internos, key=lambda p: nov[p])
                        aceitas.append(refinar(melhor))
                        mudou = True
                        break
    fronteiras = [0] + sorted(set(aceitas)) + [nb]
    partes = []
    for n, (a, b) in enumerate(zip(fronteiras[:-1], fronteiras[1:]), start=1):
        conf = 1.0 if a == 0 else float(min(1.0, nov[min(a, nb - 1)] / nmax))
        partes.append({
            "nome": f"Parte {n}",
            "inicio_s": round(0.0 if a == 0 else float(bars[a]), 3),
            "fim_s": round(float(duracao) if b == nb else float(bars[b]), 3),
            "inicio_compasso": int(a) + 1,
            "confianca": round(conf, 2),
        })
    return partes, bars[:-1]


def faixas_com_extras(pasta, duracao):
    """Faixas do template atual, se a pessoa acrescentou alguma no app (sax, metais...) e a
    música é a mesma. Preparar de novo refaz a análise, mas não joga fora essas faixas."""
    try:
        antigo = json.loads((pasta / "template.json").read_text(encoding="utf-8"))
        faixas = antigo["faixas"]
        mesma = abs(antigo["duracao_s"] - duracao) < 0.05
        inteiras = all((pasta / f["arquivo"]).is_file() for f in faixas)
        return faixas if mesma and inteiras and any(f.get("extra") for f in faixas) else None
    except (OSError, ValueError, KeyError, TypeError):
        return None


# --------------------------------------------------------------- principal
def main():
    ap = argparse.ArgumentParser(description="Pitaya - protótipo fase 1 (v2)")
    ap.add_argument("musica", help="caminho do MP3 (ou WAV/FLAC/OGG)")
    ap.add_argument("--saida", default="biblioteca", help="pasta da biblioteca")
    ap.add_argument("--bpm", type=float, default=None)
    ap.add_argument("--partes", type=int, default=None)
    ap.add_argument("--sem-separar", action="store_true")
    ap.add_argument("--reusar-stems", action="store_true",
                    help="se os stems já existem na pasta da música, não roda o Demucs de novo")
    ap.add_argument("--pasta", default=None,
                    help="pasta exata da música (o app usa); padrão: <saida>/<slug do título>")
    a = ap.parse_args()

    entrada = Path(a.musica)
    if not entrada.exists():
        sys.exit(f"Arquivo não encontrado: {entrada}")

    titulo = entrada.stem
    pasta = Path(a.pasta) if a.pasta else Path(a.saida) / slug(titulo)
    pasta.mkdir(parents=True, exist_ok=True)

    etapa(0, 3, "Lendo o arquivo...")
    log(f"Lendo {entrada.name}...")
    y = carregar_audio(entrada)
    duracao = y.shape[1] / SR
    log(f"Duração: {duracao:.1f}s")

    faixas = []
    y_bateria = None
    y_ritmo = y
    pasta_stems = pasta / "stems"
    ja_existem = a.reusar_stems and (pasta_stems / "drums.flac").exists()

    if a.sem_separar and not ja_existem:
        log("Pulando a separação (modo de teste).")
    else:
        if ja_existem:
            etapa(85, 88, "Reaproveitando os stems que já existem...")
            log("Reaproveitando os stems que já existem (Demucs não será executado).")
            caminhos = {c.stem: c for c in sorted(pasta_stems.glob("*.flac"))}
        else:
            caminhos = separar_stems(y, pasta_stems)
        for nome in ("drums", "bass", "other", "vocals"):
            if nome in caminhos:
                faixas.append({
                    "id": nome,
                    "nome": NOMES_FAIXAS.get(nome, nome),
                    "arquivo": f"stems/{caminhos[nome].name}",
                })
        com_extras = faixas_com_extras(pasta, duracao)
        if com_extras:
            log("Mantendo as faixas que você acrescentou nesta música.")
            faixas = com_extras
        d, _ = sf.read(str(caminhos["drums"]), dtype="float32", always_2d=True)
        y_bateria = d.T
        y_ritmo = y_bateria.copy()
        if "bass" in caminhos:
            b, _ = sf.read(str(caminhos["bass"]), dtype="float32", always_2d=True)
            n = min(y_ritmo.shape[1], b.shape[0])
            y_ritmo = y_ritmo[:, :n] + 0.5 * b.T[:, :n]

    etapa(88, 92, "Detectando BPM e grade de batidas...")
    log("Detectando BPM e grade de batidas...")
    bpm, batidas = analisar_batidas(y_ritmo, a.bpm)
    ref = y_bateria if y_bateria is not None else y
    batidas, desvio = refinar_fase(batidas, ref)
    log(f"BPM estimado: {bpm:.1f}  ({len(batidas)} batidas, ajuste fino de {desvio * 1000:+.0f} ms)")

    etapa(92, 94, "Procurando o 1º tempo do compasso...")
    log("Procurando o 1º tempo do compasso...")
    idx1, conf1 = achar_primeiro_tempo(batidas, ref)
    log(f"O '1' do compasso é a batida {idx1 + 1} da grade (confiança {conf1:.1f}x; "
        f"acima de ~2x é confiável)")

    etapa(94, 99, "Sugerindo as partes da música...")
    log("Sugerindo as partes da música (por compasso)...")
    partes, compassos = sugerir_partes(y, batidas, duracao, idx1, y_bateria, a.partes)
    fim_audio = fim_do_audio(y)
    log(f"{len(partes)} partes sugeridas; a música termina em {fim_audio:.1f}s "
        f"(renomeie depois: Verso, Refrão...)")
    for p in partes:
        log(f"   {p['nome']}: {p['inicio_s']:7.1f}s -> {p['fim_s']:7.1f}s  "
            f"(compasso {p['inicio_compasso']}, confiança {p['confianca']})")

    template = {
        "formato": "pitaya-template",
        "versao": 2,
        "titulo": titulo,
        "arquivo_original": entrada.name,
        "duracao_s": round(duracao, 3),
        "fim_audio_s": round(fim_audio, 3),
        "taxa_amostragem": SR,
        "bpm": round(bpm, 2),
        "compasso": [4, 4],
        "primeiro_tempo_idx": int(idx1),
        "primeiro_tempo_confianca": round(conf1, 2),
        "batidas_s": [round(float(t), 4) for t in batidas],
        "compassos_s": [round(float(t), 4) for t in compassos],
        "partes": partes,
        "faixas": faixas,
        "guia": {"idioma": "pt-BR", "antecedencia_batidas": 4, "ativo": True},
        "metronomo": {"ativo": True, "contagem_inicial_batidas": 4, "acentuar_primeiro_tempo": True},
    }
    destino = pasta / "template.json"
    destino.write_text(json.dumps(template, ensure_ascii=False, indent=2), encoding="utf-8")
    log(f"Pronto! Template salvo em: {destino}")
    print(f"[Pitaya:pasta] {pasta.resolve()}", flush=True)
    etapa(100, 100, "Pronto!")


if __name__ == "__main__":
    main()
