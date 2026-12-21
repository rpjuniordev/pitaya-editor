import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { iniciarApoio } from "./apoio";
import { iniciarSobre } from "./sobre";

interface Parte { nome: string; inicio_s: number; fim_s: number; confianca: number; inicio_compasso: number }
interface FaixaInfo { id: string; nome: string; extra: boolean }
interface InfoMusica {
  pasta: string; titulo: string; duracao_s: number; fim_audio_s: number;
  bpm: number; primeiro_tempo_idx: number; antecedencia_batidas: number;
  compassos_s: number[]; faixas: FaixaInfo[]; partes: Parte[]; avisos: string[]; picos: number[];
}
interface ItemBiblioteca { pasta: string; titulo: string; bpm: number; duracao_s: number }
interface Estado { tocando: boolean; contando: boolean; posicao_s: number; duracao_s: number; saida_caiu?: boolean }
interface EstadoFaixa { volume: number; mudo: boolean; solo: boolean }

// cores das partes: sem rosa nem verde, que são reservados para "já tocado" e "cursor/aviso de voz"
const CORES = ["#5b8def", "#f5a524", "#a78bfa", "#22d3ee", "#facc15", "#94a3b8"];
const ROSA = "#ff007f";
const VERDE = "#39ff14";
const CINZA_ONDA = "rgba(179, 179, 179, 0.38)";

const svg = (corpo: string, tam = 20) =>
  `<svg viewBox="0 0 24 24" width="${tam}" height="${tam}" fill="currentColor" aria-hidden="true">${corpo}</svg>`;
/** Seta em volta de um 5: pular 5 segundos para trás ou para a frente. */
function pulo(frente: boolean): string {
  const seta = '<path d="M11.5 4.5a8 8 0 1 1-7.4 5M11.5 4.5 14.6 1.6M11.5 4.5l3.1 2.9" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>';
  return svg((frente ? `<g transform="matrix(-1 0 0 1 24 0)">${seta}</g>` : seta) +
    '<text x="12" y="16.2" text-anchor="middle" font-size="10" font-weight="700">5</text>', 26);
}
const ICONES = {
  tocar: svg('<path d="M8 5.14v13.72a1 1 0 0 0 1.5.86l11-6.86a1 1 0 0 0 0-1.72l-11-6.86A1 1 0 0 0 8 5.14Z"/>'),
  pausar: svg('<rect x="6" y="5" width="4" height="14" rx="1.2"/><rect x="14" y="5" width="4" height="14" rx="1.2"/>'),
  inicio: svg('<rect x="5" y="5" width="2.6" height="14" rx="1.2"/><path d="M19 5.6v12.8a.8.8 0 0 1-1.25.66l-9-6.4a.8.8 0 0 1 0-1.32l9-6.4A.8.8 0 0 1 19 5.6Z"/>', 24),
  esquerda: svg('<path d="M14.5 5.5 8 12l6.5 6.5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>', 16),
  direita: svg('<path d="M9.5 5.5 16 12l-6.5 6.5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>', 16),
  voltar5: pulo(false),
  avancar5: pulo(true),
  menu: svg('<path d="M4 6.5h16M4 12h16M4 17.5h16" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>', 24),
  lixeira: svg('<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.9 12.5h9.2L17.5 7M10.2 10.5v5.5M13.8 10.5v5.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>', 16),
  lapis: svg('<path d="M4.5 19.5l.9-4L16 4.9a1.9 1.9 0 0 1 2.7 0l.4.4a1.9 1.9 0 0 1 0 2.7L8.5 18.6l-4 .9Z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>', 16),
  ouvir: svg('<path d="M8 5.14v13.72a1 1 0 0 0 1.5.86l11-6.86a1 1 0 0 0 0-1.72l-11-6.86A1 1 0 0 0 8 5.14Z"/>', 14),
};

/** Mesma regra do motor: "Pré-refrão 2" -> "pre-refrao". */
function chaveNome(nome: string): string {
  return nome.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().trim()
    .replace(/[\d\s]+$/, "").replace(/\s+/g, "-");
}
/** Nomes com voz guia (um .wav para cada em src-tauri/vozes), em ordem alfabética. */
const NOMES = [
  "Ataque", "Cresce", "Crescendo", "Desce o tom", "Final", "Grande pausa", "Instrumental", "Interlúdio",
  "Intro", "Pausa", "Ponte", "Pós-refrão", "Pré-refrão", "Refrão", "Repete", "Saída", "Segura",
  "Sobe o tom", "Solo", "Suave", "Última vez", "Verso",
];
const NOMES_CHAVE = new Set(NOMES.map(chaveNome));
const WINDOWS = /Windows/i.test(navigator.userAgent);
const LIXEIRA = WINDOWS ? "Lixeira do Windows" : "Lixeira";
const GERENCIADOR = WINDOWS ? "Explorer" : "gerenciador de arquivos";
let basePadrao = "C:\\Pitaya\\biblioteca"; // fora do Windows, quem diz é o motor (comando "ambiente")

let info: InfoMusica | null = null;
let faixas: EstadoFaixa[] = [];
let metroAtivo = false;
let guiaAtivo = true;
let acentoAtivo = false; // padrão: todos os cliques do metrônomo iguais
let ultimoEstado: Estado | null = null;
let ultimoIdx = -2;
let ultimoTocando = false;
let wake: WakeLockSentinel | null = null;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

function h<K extends keyof HTMLElementTagNameMap>(
  tag: K, props: Partial<HTMLElementTagNameMap[K]> & { class?: string } = {}, ...filhos: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  const { class: classe, ...resto } = props as Record<string, unknown>;
  if (classe) el.className = classe as string;
  Object.assign(el, resto);
  for (const f of filhos) el.append(f);
  return el;
}

function fmt(s: number): string {
  const t = Math.max(0, Math.floor(s));
  return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, "0")}`;
}

function aviso(msg: string, tipo: "" | "erro" | "aviso" = "") {
  const el = $("status");
  el.textContent = msg;
  el.className = "status" + (tipo ? " " + tipo : "");
}

async function chamar<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    aviso(String(e), "erro");
    return undefined;
  }
}

// ---------------------------------------------------------------- biblioteca
let listaNaTela = ""; // o que já está desenhado, para não refazer a lista à toa

/** Ao voltar para a janela, mostra o que mudou na pasta (música copiada ou apagada à mão). */
async function conferirBiblioteca() {
  const base = baseAtual();
  const itens = await invoke<ItemBiblioteca[]>("listar_biblioteca", { base }).catch(() => null);
  if (itens && base === baseAtual() && JSON.stringify(itens) !== listaNaTela) await atualizarBiblioteca();
}

async function atualizarBiblioteca() {
  const base = baseAtual();
  localStorage.setItem("pitaya.base", base);
  $("baseCaminho").textContent = $("baseCaminho").title = base;
  const itens = await chamar<ItemBiblioteca[]>("listar_biblioteca", { base });
  const lista = $("lista");
  lista.replaceChildren();
  listaNaTela = JSON.stringify(itens);
  if (!itens) return;
  if (itens.length === 0) {
    lista.append(h("li", { class: "vazio-lista" }, "Nenhuma música encontrada nesta pasta."));
    return;
  }
  for (const it of itens) {
    const apagar = h("button", { class: "item-excluir", title: "Excluir da biblioteca", ariaLabel: `Excluir ${it.titulo}` });
    apagar.innerHTML = ICONES.lixeira;
    const li = h("li", { class: "item" + (it.pasta === info?.pasta ? " ativo" : "") },
      h("div", { class: "item-texto" },
        h("div", { class: "item-titulo" }, it.titulo),
        h("div", { class: "item-meta" }, `${Math.round(it.bpm)} BPM · ${fmt(it.duracao_s)}`)),
      apagar);
    li.addEventListener("click", () => abrirMusica(it.pasta, li));
    apagar.addEventListener("click", (ev) => { ev.stopPropagation(); pedirExclusao(it); });
    li.addEventListener("contextmenu", (ev) => { ev.preventDefault(); abrirMenuItem(it, ev.clientX, ev.clientY); });
    lista.append(li);
  }
}

// excluir música: botão direito ou ícone da lixeira -> confirmação -> Lixeira do sistema
let itemMenu: ItemBiblioteca | null = null;
let itemExcluir: ItemBiblioteca | null = null;

function abrirMenuItem(it: ItemBiblioteca, x: number, y: number) {
  if (document.documentElement.classList.contains("android")) return;
  itemMenu = it;
  const m = $("menuItem");
  m.hidden = false;
  m.style.left = `${Math.min(x, window.innerWidth - m.offsetWidth - 4)}px`;
  m.style.top = `${Math.min(y, window.innerHeight - m.offsetHeight - 4)}px`;
}
function pedirExclusao(it: ItemBiblioteca) {
  if (preparando) {
    aviso("Espere a preparação da música terminar antes de excluir.", "aviso");
    return;
  }
  itemExcluir = it;
  $("excluirTexto").textContent = `Excluir "${it.titulo}" da biblioteca?`;
  $("excluirMsg").textContent = "";
  $<HTMLInputElement>("excluirArquivos").checked = false; // apagar arquivos é sempre escolha explícita
  explicarExclusao();
  $<HTMLDialogElement>("excluir").showModal();
}
function explicarExclusao() {
  const tudo = $<HTMLInputElement>("excluirArquivos").checked;
  $("excluirSim").textContent = tudo ? "Excluir tudo" : "Tirar da lista";
  $("excluirExplica").textContent = tudo
    ? `A pasta da música vai para a ${LIXEIRA}. O arquivo original (MP3) não é apagado.`
    : "A música sai da lista, mas os arquivos continuam no disco.";
}
async function confirmarExclusao() {
  const it = itemExcluir;
  if (!it) return;
  const tudo = $<HTMLInputElement>("excluirArquivos").checked;
  const sim = $<HTMLButtonElement>("excluirSim");
  sim.disabled = true;
  try {
    await invoke("excluir_musica", { pasta: it.pasta, base: baseAtual(), apagarArquivos: tudo });
  } catch (e) {
    $("excluirMsg").textContent = String(e);
    return;
  } finally {
    sim.disabled = false;
  }
  $<HTMLDialogElement>("excluir").close();
  if (info?.pasta === it.pasta) {
    await chamar("pausar");
    info = null;
    historico = [];
    $("player").hidden = true;
    $("vazio").hidden = false;
    $("app").classList.remove("player-ativo");
    void atualizarWakeLock(false);
  }
  await atualizarBiblioteca();
  aviso(tudo ? `"${it.titulo}" foi para a ${LIXEIRA}.`
    : `"${it.titulo}" saiu da lista. Os arquivos continuam em ${it.pasta}`);
}
function iniciarExclusao() {
  const fechar = () => { $("menuItem").hidden = true; };
  $("menuExcluir").addEventListener("click", () => { fechar(); if (itemMenu) pedirExclusao(itemMenu); });
  document.addEventListener("pointerdown", (ev) => { if (!$("menuItem").contains(ev.target as Node)) fechar(); });
  window.addEventListener("keydown", (ev) => { if (ev.key === "Escape") fechar(); });
  window.addEventListener("blur", fechar);
  $("excluirNao").addEventListener("click", () => $<HTMLDialogElement>("excluir").close());
  $("excluirArquivos").addEventListener("change", explicarExclusao);
  $("excluirSim").addEventListener("click", () => void confirmarExclusao());
  tornarArrastavel($<HTMLDialogElement>("excluir"), $("excluirTopo"));
}

/** `manter`: volume, mudo e solo por id de faixa (ao acrescentar ou tirar uma faixa). */
async function abrirMusica(pasta: string, li?: HTMLElement, manter: Record<string, EstadoFaixa> = {}) {
  aviso("Carregando as faixas...");
  $("app").classList.add("player-ativo");
  const r = await chamar<InfoMusica>("carregar_musica", { pasta });
  if (!r) return;
  document.querySelectorAll(".item.ativo").forEach((e) => e.classList.remove("ativo"));
  li?.classList.add("ativo");
  info = r;
  historico = [];
  atualizarDesfazer();
  faixas = r.faixas.map((f) => manter[f.id] ?? { volume: 1, mudo: false, solo: false });
  montarPlayer();
  if (r.avisos.length > 0) aviso(`"${r.titulo}" pronta, mas: ${r.avisos[0]}`, "aviso");
  else aviso(`"${r.titulo}" pronta.`);
  await enviarMetronomo();
  await enviarAcento();
  await enviarGuia();
  await enviarSaidas();
}

// -------------------------------------------------------------------- player
function montarPlayer() {
  if (!info) return;
  $("vazio").hidden = true;
  $("player").hidden = false;
  $("titulo").textContent = info.titulo;
  $("meta").textContent = `${info.bpm.toFixed(1)} BPM · ${fmt(info.duracao_s)} · ${info.faixas.length} faixas`;
  $("total").textContent = fmt(info.duracao_s);
  $("tituloMini").textContent = `${info.titulo} · ${Math.round(info.bpm)} BPM`;

  const mixer = $("mixer");
  mixer.replaceChildren();
  mixer.classList.toggle("tem-extras", info.faixas.some((f) => f.extra));
  info.faixas.forEach((f, i) => {
    const vol = h("input", { type: "range", min: "0", max: "1.5", step: "0.01", value: String(faixas[i].volume) });
    const pct = h("span", { class: "pct" }, "100%");
    const mudo = h("button", { class: "botao mini", title: "Mudo" }, "M");
    const solo = h("button", { class: "botao mini", title: "Solo" }, "S");
    const atualizar = () => {
      faixas[i].volume = Number(vol.value);
      pct.textContent = `${Math.round(faixas[i].volume * 100)}%`;
      mudo.classList.toggle("on-mudo", faixas[i].mudo);
      solo.classList.toggle("on-solo", faixas[i].solo);
      void chamar("definir_faixa", { indice: i, volume: faixas[i].volume, mudo: faixas[i].mudo, solo: faixas[i].solo });
    };
    vol.addEventListener("input", atualizar);
    mudo.addEventListener("click", () => { faixas[i].mudo = !faixas[i].mudo; atualizar(); });
    solo.addEventListener("click", () => { faixas[i].solo = !faixas[i].solo; atualizar(); });
    const linha = h("div", { class: "faixa" }, h("div", { class: "faixa-nome", title: f.nome }, f.nome), vol, pct, mudo, solo);
    if (f.extra) {
      const editar = h("button", { class: "faixa-editar", title: `Renomear ou tirar "${f.nome}"`, ariaLabel: `Renomear ou tirar ${f.nome}` });
      editar.innerHTML = ICONES.lapis;
      editar.addEventListener("click", () => abrirEdicaoFaixa(f));
      linha.append(editar);
    }
    mixer.append(linha);
    mudo.classList.add("mudo");
    solo.classList.add("solo");
    atualizar();
  });
  desenharPartes();
  preencherTodos();
  desenhar();
}

// ------------------------------------------------------------ faixas extras
interface Sugestao { arquivo: string; nome: string }
const NOMES_FAIXA = ["Sax", "Metais", "Cordas", "Trompete", "Trombone", "Flauta", "Piano", "Teclado", "Violão", "Guitarra", "Percussão", "Backing vocal"];
let novas: Sugestao[] = [];
let faixaEditada: FaixaInfo | null = null;
let ocupadoFaixas = false;

/** Recarrega a música sem perder os volumes que já estavam ajustados. */
async function recarregarFaixas(pasta: string) {
  if (info?.pasta !== pasta) return; // abriu outra música enquanto isto trabalhava
  const antes = Object.fromEntries(info.faixas.map((f, i) => [f.id, faixas[i]]));
  await abrirMusica(pasta, document.querySelector<HTMLElement>(".item.ativo") ?? undefined, antes);
}

function desenharNovas() {
  $("novasLista").replaceChildren(...novas.map((n) => {
    const nome = h("input", { type: "text", value: n.nome, maxLength: 40, spellcheck: false, ariaLabel: "Nome da faixa" });
    nome.setAttribute("list", "nomesFaixa");
    nome.addEventListener("input", () => { n.nome = nome.value; });
    const tirar = h("button", { class: "item-excluir", type: "button", title: "Não adicionar este arquivo", ariaLabel: "Não adicionar este arquivo" }, "✕");
    tirar.addEventListener("click", () => { novas = novas.filter((x) => x !== n); desenharNovas(); });
    const arquivo = n.arquivo.replace(/^.*[\\/]/, "");
    return h("div", { class: "nova-faixa" }, h("span", { title: n.arquivo }, arquivo), nome, tirar);
  }));
  $<HTMLButtonElement>("novasSim").disabled = novas.length === 0;
  $("novasProcurar").textContent = novas.length ? "Escolher mais…" : "Escolher arquivos…";
}
function juntarNovas(lista: Sugestao[] | undefined) {
  for (const s of lista ?? []) if (!novas.some((n) => n.arquivo === s.arquivo)) novas.push(s);
  desenharNovas();
}
async function procurarFaixas() {
  if (ocupadoFaixas) return;
  juntarNovas(await chamar<Sugestao[]>("escolher_faixas"));
}
async function abrirNovas() {
  if (!info || ocupadoFaixas) return;
  novas = [];
  $("novasMsg").textContent = "";
  $<HTMLInputElement>("novasDescontar").checked = true;
  desenharNovas();
  $<HTMLDialogElement>("novas").showModal();
}
/** Mexe nas faixas da música aberta: uma coisa de cada vez, com a janela travada. */
async function mexerNasFaixas(dlg: string, msg: string, trabalho: (pasta: string) => Promise<string>) {
  if (!info || ocupadoFaixas) return;
  const pasta = info.pasta;
  if (preparando) { $(msg).textContent = "Espere a preparação da música terminar."; return; }
  ocupadoFaixas = true;
  const janela = $<HTMLDialogElement>(dlg);
  const campos = [...janela.querySelectorAll<HTMLButtonElement | HTMLInputElement>("button, input")].filter((c) => !c.disabled);
  campos.forEach((c) => { c.disabled = true; });
  $(msg).className = "status";
  $(msg).textContent = "Trabalhando nas faixas… isso leva alguns segundos.";
  try {
    const fim = await trabalho(pasta);
    janela.close();
    await recarregarFaixas(pasta);
    if (fim) aviso(fim, "aviso");
  } catch (e) {
    $(msg).className = "status erro";
    $(msg).textContent = String(e);
  } finally {
    campos.forEach((c) => { c.disabled = false; });
    ocupadoFaixas = false;
  }
}
function abrirEdicaoFaixa(f: FaixaInfo) {
  if (ocupadoFaixas) return;
  faixaEditada = f;
  $("faixaTopo").textContent = `Faixa "${f.nome}"`;
  $<HTMLInputElement>("faixaNome").value = f.nome;
  $("faixaMsg").textContent = "";
  $<HTMLDialogElement>("faixaDlg").showModal();
}
function iniciarFaixasExtras() {
  $("nomesFaixa").append(...NOMES_FAIXA.map((n) => h("option", { value: n })));
  $("adicionarFaixa").addEventListener("click", () => void abrirNovas());
  $("novasProcurar").addEventListener("click", () => void procurarFaixas());
  $("novasNao").addEventListener("click", () => $<HTMLDialogElement>("novas").close());
  $("novasSim").addEventListener("click", () => void mexerNasFaixas("novas", "novasMsg", async (pasta) => {
    const descontar = $<HTMLInputElement>("novasDescontar").checked;
    const avisos = await invoke<string[]>("adicionar_faixas", { pasta, novas, descontar });
    return avisos.length ? `Pronto, mas: ${avisos.join(" ")}` : "";
  }));
  $("faixaNao").addEventListener("click", () => $<HTMLDialogElement>("faixaDlg").close());
  $("faixaSalvar").addEventListener("click", () => void mexerNasFaixas("faixaDlg", "faixaMsg", async (pasta) => {
    await invoke("renomear_faixa", { pasta, id: faixaEditada?.id, nome: $<HTMLInputElement>("faixaNome").value });
    return "";
  }));
  $("faixaTirar").addEventListener("click", () => void mexerNasFaixas("faixaDlg", "faixaMsg", async (pasta) => {
    await invoke("remover_faixa", { pasta, id: faixaEditada?.id });
    return `"${faixaEditada?.nome}" saiu da música e foi para a ${LIXEIRA}.`;
  }));
  for (const [d, t] of [["novas", "novasTopo"], ["faixaDlg", "faixaTopo"]]) {
    const dlg = $<HTMLDialogElement>(d);
    dlg.addEventListener("cancel", (ev) => { if (ocupadoFaixas) ev.preventDefault(); }); // Esc no meio do trabalho
    tornarArrastavel(dlg, $(t));
  }
}

// linha do tempo + editor de partes
function desenharPartes() {
  if (!info) return;
  const total = info.duracao_s;
  const partes = $("partes");
  partes.replaceChildren();
  info.partes.forEach((p, i) => {
    const cor = CORES[i % CORES.length];
    const baixa = p.confianca < 0.5;
    const el = h("div", {
      class: "parte" + (baixa ? " incerta" : ""),
      title: `${p.nome} (${fmt(p.inicio_s)} – ${fmt(p.fim_s)})` + (baixa ? " · fronteira incerta" : ""),
    }, h("span", {}, p.nome));
    el.style.left = `${(p.inicio_s / total) * 100}%`;
    el.style.width = `${((p.fim_s - p.inicio_s) / total) * 100}%`;
    el.style.setProperty("--cor", cor);
    partes.append(el);
  });

  const lista = $("editorLista");
  lista.replaceChildren();
  info.partes.forEach((p, i) => {
    const nomes = NOMES.includes(p.nome) ? NOMES : [...NOMES, p.nome];
    const sel = h("select", {}, ...nomes.map((n) => {
      const o = h("option", { value: n }, n === p.nome && !NOMES.includes(n) ? `${n} (sem voz)` : n);
      o.selected = n === p.nome;
      return o;
    }));
    sel.addEventListener("change", () => { guardarHistorico(); p.nome = sel.value; void salvarPartes(); });
    const texto = `compasso ${p.inicio_compasso} · ${fmt(p.inicio_s)}` + (p.confianca < 0.5 ? " · fronteira incerta ?" : "");
    const menos = h("button", { class: "botao", title: "Começar um compasso antes", disabled: i === 0 });
    menos.innerHTML = ICONES.esquerda;
    const mais = h("button", { class: "botao", title: "Começar um compasso depois", disabled: i === 0 });
    mais.innerHTML = ICONES.direita;
    const juntar = h("button", { class: "botao", title: "Juntar com a parte de cima", disabled: i === 0 }, "Juntar ↑");
    const ouvir = h("button", { class: "botao", title: "Tocar a partir de 2 compassos antes" });
    ouvir.innerHTML = ICONES.ouvir + "<span>Ouvir</span>";
    menos.addEventListener("click", () => moverInicio(i, -1));
    mais.addEventListener("click", () => moverInicio(i, +1));
    juntar.addEventListener("click", () => juntarComAnterior(i));
    ouvir.addEventListener("click", () => ouvirParte(i));
    const linha = h("div", { class: "linha-parte" },
      h("span", { class: "bolinha" }), sel,
      h("span", { class: "info" }, texto),
      h("div", { class: "acoes" }, menos, mais, juntar, ouvir));
    linha.style.setProperty("--cor", CORES[i % CORES.length]);
    lista.append(linha);
  });
  desenharCartoes();
}

// ---- desfazer: guarda uma cópia das partes antes de cada mudança
let historico: Parte[][] = [];
const copiar = (p: Parte[]): Parte[] => p.map((x) => ({ ...x }));

function guardarHistorico() {
  if (!info) return;
  historico.push(copiar(info.partes));
  if (historico.length > 50) historico.shift();
  atualizarDesfazer();
}
function atualizarDesfazer() {
  $<HTMLButtonElement>("desfazer").disabled = historico.length === 0;
}
async function desfazer() {
  const anterior = historico.pop();
  if (!info || !anterior) return;
  info.partes = anterior;
  atualizarDesfazer();
  if (await salvarPartes()) aviso("Última mudança desfeita.");
}

/** Cartões de atalho (celular): tocar leva ao aviso de voz da parte, um compasso antes da entrada. */
function desenharCartoes() {
  if (!info) return;
  const c = $("cartoes");
  c.replaceChildren();
  ultimoIdx = -2;
  info.partes.forEach((p, i) => {
    const el = h("button", { class: "cartao", title: p.nome },
      h("span", { class: "cartao-nome" }, p.nome),
      h("span", { class: "cartao-tempo" }, fmt(p.inicio_s)));
    el.style.setProperty("--cor", CORES[i % CORES.length]);
    el.addEventListener("click", () => void irParaParte(i));
    c.append(el);
  });
}

async function irParaParte(i: number) {
  if (!info) return;
  const t = Math.max(0, info.partes[i].inicio_s - (info.antecedencia_batidas * 60) / info.bpm);
  await chamar("ir_para", { segundos: t });
}

/** Pula alguns segundos a partir de onde a música está, tocando ou parada. */
async function pular(segundos: number) {
  if (!info || !ultimoEstado) return;
  const t = Math.min(info.duracao_s, Math.max(0, ultimoEstado.posicao_s + segundos));
  ultimoEstado.posicao_s = t; // cliques seguidos somam
  desenhar();
  await chamar("ir_para", { segundos: t });
}

async function atualizarWakeLock(ligar: boolean) {
  try {
    if (ligar && !wake && "wakeLock" in navigator) {
      wake = await navigator.wakeLock.request("screen");
      wake.addEventListener("release", () => { wake = null; });
    } else if (!ligar && wake) {
      await wake.release();
      wake = null;
    }
  } catch { /* sem suporte ou negado: segue sem manter a tela acesa */ }
}

function compassoMaisProximo(t: number): number {
  const c = info?.compassos_s ?? [];
  let melhor = 0;
  let dist = Infinity;
  for (let i = 0; i < c.length; i++) {
    const d = Math.abs(c[i] - t);
    if (d < dist) { dist = d; melhor = i; }
  }
  return melhor;
}

function renumerar() {
  if (!info) return;
  info.partes.forEach((p) => { p.inicio_compasso = compassoMaisProximo(p.inicio_s) + 1; });
}

async function salvarPartes(): Promise<boolean> {
  if (!info) return false;
  renumerar();
  desenharPartes();
  desenhar();
  try {
    await invoke("salvar_partes", { pasta: info.pasta, partes: info.partes });
    aviso("Partes salvas.");
    return true;
  } catch (e) {
    aviso(String(e), "erro");
    return false;
  }
}

function moverInicio(i: number, delta: number) {
  if (!info || i < 1) return;
  const partes = info.partes;
  const p = partes[i];
  const idx = compassoMaisProximo(p.inicio_s) + delta;
  const c = info.compassos_s;
  if (idx < 0 || idx >= c.length) return;
  const novo = c[idx];
  const minimo = partes[i - 1].inicio_s;
  const maximo = i + 1 < partes.length ? partes[i + 1].inicio_s : p.fim_s;
  if (novo <= minimo + 0.01 || novo >= maximo - 0.01) {
    aviso("Não dá para mover mais: a parte ficaria com menos de um compasso.", "aviso");
    return;
  }
  guardarHistorico();
  p.inicio_s = novo;
  p.confianca = 1;
  partes[i - 1].fim_s = novo;
  void salvarPartes();
}

function juntarComAnterior(i: number) {
  if (!info || i < 1) return;
  guardarHistorico();
  info.partes[i - 1].fim_s = info.partes[i].fim_s;
  info.partes.splice(i, 1);
  void salvarPartes();
}

function dividirNoCursor() {
  if (!info) return;
  const pos = ultimoEstado?.posicao_s ?? 0;
  const j = info.partes.findIndex((p) => pos >= p.inicio_s && pos < p.fim_s);
  if (j < 0) return;
  const b = compassoMaisProximo(pos);
  const novo = info.compassos_s[b];
  const atual = info.partes[j];
  if (novo <= atual.inicio_s + 0.01 || novo >= atual.fim_s - 0.01) {
    aviso("Posicione o cursor dentro da parte, a pelo menos um compasso das bordas.", "aviso");
    return;
  }
  guardarHistorico();
  const nova: Parte = { nome: "Nova parte", inicio_s: novo, fim_s: atual.fim_s, confianca: 1, inicio_compasso: b + 1 };
  atual.fim_s = novo;
  info.partes.splice(j + 1, 0, nova);
  void salvarPartes();
}

async function ouvirParte(i: number) {
  if (!info) return;
  const inicio = Math.max(0, info.partes[i].inicio_s - (8 * 60) / info.bpm);
  await chamar("ir_para", { segundos: inicio });
  if (!ultimoEstado?.tocando) await chamar("tocar", { contagem: 0 });
}

/** Mouse na barra: perto de uma fronteira, arrasta a fronteira (encaixa no compasso);
 *  no resto, clique ou arraste move o cursor. */
let arrastandoCursor: number | null = null;
function ligarArrasteNaLinha() {
  const linha = $("linha");
  const MARGEM = 6; // px de cada lado da fronteira
  let fronteira = -1;
  let antes: Parte[] | null = null;
  let ultimoSeek = 0;

  const tempoEm = (x: number) => {
    const r = linha.getBoundingClientRect();
    return Math.min(1, Math.max(0, (x - r.left) / r.width)) * (info?.duracao_s ?? 0);
  };
  const fronteiraEm = (x: number): number => {
    if (!info || document.documentElement.classList.contains("android")) return -1;
    const r = linha.getBoundingClientRect();
    let melhor = -1;
    let dist = MARGEM + 0.01;
    info.partes.forEach((p, i) => {
      if (i === 0) return;
      const d = Math.abs(r.left + (p.inicio_s / info!.duracao_s) * r.width - x);
      if (d < dist) { dist = d; melhor = i; }
    });
    return melhor;
  };
  const posicionar = () => {
    if (!info) return;
    const els = $("partes").children;
    info.partes.forEach((p, i) => {
      const el = els[i] as HTMLElement;
      el.style.left = `${(p.inicio_s / info!.duracao_s) * 100}%`;
      el.style.width = `${((p.fim_s - p.inicio_s) / info!.duracao_s) * 100}%`;
    });
  };
  const moverFronteira = (x: number) => {
    if (!info || fronteira < 1) return;
    const c = info.compassos_s;
    const p = info.partes[fronteira];
    const ant = info.partes[fronteira - 1];
    // só compassos que deixam as duas partes vizinhas com algum tamanho
    const validos = c.filter((t) => t > ant.inicio_s + 0.01 && t < p.fim_s - 0.01);
    if (validos.length === 0) return;
    const alvo = tempoEm(x);
    const novo = validos.reduce((m, t) => (Math.abs(t - alvo) < Math.abs(m - alvo) ? t : m));
    if (novo === p.inicio_s) return;
    p.inicio_s = novo;
    ant.fim_s = novo;
    posicionar();
    desenharOnda();
    aviso(`${p.nome}: começa no compasso ${compassoMaisProximo(novo) + 1} (${fmt(novo)})`);
  };
  const terminar = (salvar: boolean) => {
    if (fronteira > 0 && info && antes) {
      const mudou = info.partes[fronteira].inicio_s !== antes[fronteira].inicio_s;
      if (!salvar) {
        info.partes = antes;
        desenharPartes();
      } else if (mudou) {
        info.partes[fronteira].confianca = 1;
        historico.push(antes);
        if (historico.length > 50) historico.shift();
        atualizarDesfazer();
        void salvarPartes();
      }
    } else if (arrastandoCursor !== null && salvar) {
      const t = arrastandoCursor;
      if (ultimoEstado) ultimoEstado.posicao_s = t;
      void chamar("ir_para", { segundos: t });
    }
    fronteira = -1;
    antes = null;
    arrastandoCursor = null;
    linha.classList.remove("movendo");
  };

  linha.addEventListener("pointerdown", (ev) => {
    if (!info || ev.button !== 0) return;
    ev.preventDefault();
    linha.setPointerCapture(ev.pointerId);
    fronteira = fronteiraEm(ev.clientX);
    if (fronteira > 0) {
      antes = copiar(info.partes);
      linha.classList.add("movendo");
    } else {
      arrastandoCursor = tempoEm(ev.clientX);
      desenhar();
    }
  });
  linha.addEventListener("pointermove", (ev) => {
    if (!linha.hasPointerCapture(ev.pointerId)) {
      linha.classList.toggle("na-fronteira", fronteiraEm(ev.clientX) > 0);
      return;
    }
    if (fronteira > 0) { moverFronteira(ev.clientX); return; }
    if (arrastandoCursor === null) return;
    arrastandoCursor = tempoEm(ev.clientX);
    desenhar();
    // tocando: o som acompanha, sem mandar comandos demais
    if (ultimoEstado?.tocando && Date.now() - ultimoSeek > 120) {
      ultimoSeek = Date.now();
      void chamar("ir_para", { segundos: arrastandoCursor });
    }
  });
  linha.addEventListener("pointerup", () => terminar(true));
  linha.addEventListener("pointercancel", () => terminar(false));
  linha.addEventListener("pointerleave", () => linha.classList.remove("na-fronteira"));
}

function parteEm(t: number): Parte | undefined {
  return info?.partes.find((p) => t >= p.inicio_s && t < p.fim_s);
}

function desenhar() {
  if (!info) return;
  const e = ultimoEstado;
  const pos = arrastandoCursor ?? e?.posicao_s ?? 0;
  $("tempo").textContent = fmt(pos);
  $("cabeca").style.left = `${Math.min(100, (pos / info.duracao_s) * 100)}%`;
  const botao = $("tocar");
  const rotulo = e?.contando ? ICONES.pausar + "<span>Contagem…</span>"
    : e?.tocando ? ICONES.pausar + "<span>Pausar</span>"
    : ICONES.tocar + "<span>Tocar</span>";
  if (botao.dataset.rotulo !== rotulo) { botao.innerHTML = rotulo; botao.dataset.rotulo = rotulo; }
  botao.classList.toggle("tocando", !!e?.tocando);
  const p = parteEm(pos);
  $("parteAtual").textContent = p ? p.nome : "";
  const idx = info.partes.findIndex((q) => pos >= q.inicio_s && pos < q.fim_s);
  if (idx !== ultimoIdx) {
    ultimoIdx = idx;
    const cartoes = document.querySelectorAll<HTMLElement>(".cartao");
    cartoes.forEach((el, k) => el.classList.toggle("ativo", k === idx));
    cartoes[idx]?.scrollIntoView({ inline: "center", block: "nearest", behavior: "smooth" });
  }
  const tocando = !!e?.tocando;
  if (tocando !== ultimoTocando) {
    ultimoTocando = tocando;
    void atualizarWakeLock(tocando);
  }
  desenharOnda();
}

/** Pinta a parte preenchida do controle deslizante (a variável --p é lida pelo CSS). */
function preencher(el: HTMLInputElement) {
  const min = Number(el.min || 0);
  const max = Number(el.max || 100);
  const pct = ((Number(el.value) - min) / (max - min)) * 100;
  el.style.setProperty("--p", `${Math.min(100, Math.max(0, pct))}%`);
}
function preencherTodos() {
  document.querySelectorAll<HTMLInputElement>('input[type="range"]').forEach(preencher);
}

/** Forma de onda em barras: rosa = já tocado, cinza = falta tocar, verde embaixo = aviso de voz. */
function desenharOnda() {
  if (!info) return;
  const cv = $<HTMLCanvasElement>("onda");
  const dpr = window.devicePixelRatio || 1;
  const w = cv.clientWidth;
  const alt = cv.clientHeight;
  if (w === 0 || alt === 0) return;
  if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(alt * dpr)) {
    cv.width = Math.round(w * dpr);
    cv.height = Math.round(alt * dpr);
  }
  const ctx = cv.getContext("2d");
  if (!ctx) return;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, alt);

  const picos = info.picos;
  const n = picos.length;
  if (n > 0) {
    const topo = 22;      // espaço para o nome das partes
    const base = 14;      // espaço para os avisos de voz
    const meio = topo + (alt - topo - base) / 2;
    const meia = (alt - topo - base) / 2 - 1;
    const barras = Math.max(20, Math.floor(w / 4));
    const frac = (arrastandoCursor ?? ultimoEstado?.posicao_s ?? 0) / info.duracao_s;
    for (let b = 0; b < barras; b++) {
      const ini = Math.floor((b * n) / barras);
      const fim = Math.max(ini + 1, Math.floor(((b + 1) * n) / barras));
      let m = 0;
      for (let k = ini; k < fim && k < n; k++) m = Math.max(m, picos[k]);
      const h2 = Math.max(1.5, Math.pow(m, 0.75) * meia);
      ctx.fillStyle = b / barras < frac ? ROSA : CINZA_ONDA;
      ctx.fillRect(b * 4, meio - h2, 3, h2 * 2);
    }
  }
  // avisos de voz: um traço verde embaixo, no instante em que a voz começa
  ctx.fillStyle = VERDE;
  for (const p of info.partes) {
    if (!NOMES_CHAVE.has(chaveNome(p.nome))) continue;
    const t = p.inicio_s - (info.antecedencia_batidas * 60) / info.bpm;
    // a primeira parte é falada antes da contagem: o aviso fica encostado no começo
    const x = Math.max(4, (t / info.duracao_s) * w);
    ctx.fillRect(x - 1, alt - 12, 2.5, 12);
    ctx.beginPath();
    ctx.arc(x, alt - 13, 3.2, 0, Math.PI * 2);
    ctx.fill();
  }
}

async function alternarTocar() {
  if (!info) return;
  if (ultimoEstado?.tocando) await chamar("pausar");
  else await chamar("tocar", { contagem: Number($<HTMLSelectElement>("contagem").value) });
}

async function enviarMetronomo() {
  const volume = Number($<HTMLInputElement>("metroVol").value);
  $("metro").classList.toggle("on", metroAtivo);
  $("metroPct").textContent = `${Math.round(volume * 100)}%`;
  await chamar("definir_metronomo", { ativo: metroAtivo, volume });
}

async function enviarAcento() {
  $("acento").classList.toggle("on", acentoAtivo);
  await chamar("definir_acento", { ativo: acentoAtivo });
}

/** Corrige o tempo 1 desta música; as fronteiras das partes acompanham. */
let movendoTempo1 = false;
async function moverTempo1(delta: number) {
  if (!info || movendoTempo1) return;
  movendoTempo1 = true;
  const musica = info;
  try {
    const r = await invoke<{ primeiro_tempo_idx: number; compassos_s: number[]; partes: Parte[] }>(
      "mover_tempo_1", { pasta: musica.pasta, delta });
    if (info !== musica) return; // abriu outra música nesse meio-tempo
    Object.assign(musica, r);
    historico = []; // as posições antigas não combinam mais com o compasso novo
    atualizarDesfazer();
    desenharPartes();
    desenhar();
    aviso(`Tempo 1 movido uma batida para ${delta > 0 ? "a frente" : "trás"}. As partes acompanharam.`
      + (acentoAtivo && metroAtivo ? "" : " Ligue o Metrônomo e o Acento para conferir."));
  } catch (e) {
    aviso(String(e), "erro");
  } finally {
    movendoTempo1 = false;
  }
}

async function enviarGuia() {
  const volume = Number($<HTMLInputElement>("guiaVol").value);
  $("guia").classList.toggle("on", guiaAtivo);
  $("guiaPct").textContent = `${Math.round(volume * 100)}%`;
  await chamar("definir_guia", { ativo: guiaAtivo, volume });
}

/** Volume geral: multiplica o das faixas, sem mexer no metrônomo nem na voz guia. */
async function enviarMaster() {
  const volume = Number($<HTMLInputElement>("masterVol").value);
  $("masterPct").textContent = `${Math.round(volume * 100)}%`;
  await chamar("definir_master", { volume });
}

// ------------------------------------------------------- saída de cada som
/** dispositivo null = saída principal; canal a partir de 0; mono = um canal só */
interface Rota { dispositivo: string | null; canal: number; mono: boolean }
interface Saida { nome: string; canais: number; principal: boolean }
interface Rotas {
  /** id da faixa (vale para todas as músicas), "metronomo" ou "guia" -> destino */
  sons: Record<string, Rota>;
  /** nome da saída ("" = principal) -> atraso em ms */
  atrasos: Record<string, number>;
}

const PRINCIPAL: Rota = { dispositivo: null, canal: 0, mono: false };
let rotas: Rotas = { sons: {}, atrasos: {} };
let saidas: Saida[] = [];

const sonsDaMusica = () => [
  ...(info?.faixas ?? []).map((f) => ({ id: `faixa:${f.id}`, nome: f.nome })),
  { id: "metronomo", nome: "Metrônomo" },
  { id: "guia", nome: "Voz guia" },
];
const rotaDe = (id: string): Rota => rotas.sons[id] ?? PRINCIPAL;
const chaveRota = (r: Rota) => JSON.stringify([r.dispositivo, r.canal, r.mono]);
/** Saídas em uso ("" = principal). */
const saidasUsadas = () => [...new Set(sonsDaMusica().map((s) => rotaDe(s.id).dispositivo ?? ""))];

async function enviarSaidas() {
  localStorage.setItem("pitaya.saidas", JSON.stringify(rotas));
  const usadas = saidasUsadas();
  const pedido = {
    faixas: (info?.faixas ?? []).map((f) => rotaDe(`faixa:${f.id}`)),
    metronomo: rotaDe("metronomo"),
    guia: rotaDe("guia"),
    // com uma saída só, atraso não serve para nada
    atrasos: usadas.length < 2 ? [] : usadas.map((n) => ({ dispositivo: n || null, ms: rotas.atrasos[n] ?? 0 })),
  };
  $("saidas").classList.toggle("separado", sonsDaMusica().some((s) => chaveRota(rotaDe(s.id)) !== chaveRota(PRINCIPAL)));
  const avisos = await chamar<string[]>("definir_saidas", { pedido });
  $("rotasMsg").textContent = avisos?.join(" ") ?? "";
  if (avisos?.length) aviso(avisos.join(" "), "aviso");
}

function opcoesDaSaida(s: Saida): HTMLOptGroupElement {
  const grupo = h("optgroup", { label: s.principal ? `${s.nome} (principal)` : s.nome });
  // "Alto-falantes (Realtek High Definition Audio)" -> "Alto-falantes"; o nome inteiro fica no grupo
  const curto = s.nome.replace(/ \([^()]*\)$/, "");
  const opcao = (texto: string, canal: number, mono: boolean) => grupo.append(
    h("option", { value: chaveRota({ dispositivo: s.principal ? null : s.nome, canal, mono }) }, curto + texto));
  if (s.canais < 2) { opcao("", 0, false); return grupo; }
  for (let c = 0; c + 1 < s.canais; c += 2) {
    opcao(s.canais === 2 ? "" : `: canais ${c + 1} e ${c + 2}`, c, false);
  }
  for (let c = 0; c < s.canais; c++) {
    opcao(s.canais === 2 ? `: só o lado ${c === 0 ? "esquerdo" : "direito"}` : `: só o canal ${c + 1}`, c, true);
  }
  return grupo;
}

function desenharRotas() {
  const lista = $("rotasLista");
  lista.replaceChildren();
  for (const som of sonsDaMusica()) {
    const sel = h("select", {}, ...saidas.map(opcoesDaSaida));
    const atual = rotaDe(som.id);
    sel.value = chaveRota(atual);
    if (sel.selectedIndex < 0) { // saída guardada que não está conectada agora
      sel.prepend(h("option", { value: chaveRota(atual) }, `${atual.dispositivo ?? "Principal"} (desconectada)`));
      sel.selectedIndex = 0;
    }
    sel.addEventListener("change", () => {
      const [dispositivo, canal, mono] = JSON.parse(sel.value) as [string | null, number, boolean];
      rotas.sons[som.id] = { dispositivo, canal, mono };
      void enviarSaidas();
      desenharAtrasos();
    });
    lista.append(h("label", {}, h("span", {}, som.nome), sel));
  }
  desenharAtrasos();
}

/** O ajuste de atraso só aparece quando os sons saem por aparelhos diferentes. */
function desenharAtrasos() {
  const usadas = saidasUsadas();
  $("rotasAtrasos").hidden = usadas.length < 2;
  $("rotasAtrasosLista").replaceChildren(...usadas.map((n) => {
    const ms = h("input", { type: "number", min: "0", max: "1000", step: "5", value: String(rotas.atrasos[n] ?? 0) });
    ms.addEventListener("change", () => {
      rotas.atrasos[n] = Math.min(1000, Math.max(0, Number(ms.value) || 0));
      ms.value = String(rotas.atrasos[n]);
      void enviarSaidas();
    });
    return h("label", {}, h("span", {}, `${n || saidas.find((s) => s.principal)?.nome || "Principal"} (ms)`), ms);
  }));
}

async function abrirRotas() {
  saidas = await chamar<Saida[]>("listar_saidas") ?? [];
  if (saidas.length === 0) return;
  desenharRotas();
  $<HTMLDialogElement>("rotas").showModal();
  await enviarSaidas(); // reabre uma saída que tenha sido reconectada
}

function iniciarSaidas() {
  try {
    const g = JSON.parse(localStorage.getItem("pitaya.saidas") ?? "{}") as Partial<Rotas>;
    rotas = { sons: g.sons ?? {}, atrasos: g.atrasos ?? {} };
  } catch { /* configuração estragada: volta ao padrão */ }
  const dlg = $<HTMLDialogElement>("rotas");
  const usar = (rota: (id: string) => Rota) => {
    for (const s of sonsDaMusica()) rotas.sons[s.id] = rota(s.id);
    desenharRotas();
    void enviarSaidas();
  };
  $("saidas").addEventListener("click", () => void abrirRotas());
  $("rotasFechar").addEventListener("click", () => dlg.close());
  $("rotasJunto").addEventListener("click", () => usar(() => ({ ...PRINCIPAL })));
  $("rotasDividir").addEventListener("click", () => usar((id) =>
    ({ dispositivo: null, canal: id.startsWith("faixa:") ? 1 : 0, mono: true })));
  tornarArrastavel(dlg, $("rotasTopo"));
}

// ----------------------------------------------------------- preparar música
interface Verificacao { pasta: string; titulo: string; tem_template: boolean; tem_stems: boolean }
interface ConfigPreparo { python: string; script: string }
interface Progresso { pct: number; etapa: string; linha: string | null }
interface FimPreparo { ok: boolean; cancelado: boolean; pasta: string | null; erro: string | null }

const EXT_AUDIO = /\.(mp3|wav|flac|ogg|m4a)$/i;
let preparando = false;
let prepInicio = 0;

function prepMsg(msg: string) {
  $("prepMsg").textContent = msg;
}

function prepTela(qual: "form" | "andamento") {
  prepMsg("");
  $("prepForm").hidden = qual !== "form";
  $("prepAndamento").hidden = qual !== "andamento";
}

function mostrarConfigPreparo(mostrar: boolean) {
  const c = document.querySelector(".prep-config") as HTMLDetailsElement;
  c.hidden = !mostrar;
  c.open = mostrar;
}

let procurando = false;
/** Abre a janela "Procurar" do sistema e põe o arquivo escolhido no campo. */
async function procurarMusica() {
  if (procurando) return;
  procurando = true;
  try {
    const arq = await invoke<string | null>("escolher_musica");
    if (arq) {
      $<HTMLInputElement>("prepArquivo").value = arq;
      prepMsg("");
    }
  } catch (e) {
    prepMsg(String(e));
  } finally {
    procurando = false;
  }
}

/** Arrastar a janela "Preparar música" pelo título, sem deixar sair da tela. */
function tornarArrastavel(dlg: HTMLDialogElement, alca: HTMLElement) {
  let dx = 0;
  let dy = 0;
  const mover = (x: number, y: number) => {
    const r = dlg.getBoundingClientRect();
    dlg.style.margin = "0";
    dlg.style.left = `${Math.max(0, Math.min(x, window.innerWidth - r.width))}px`;
    dlg.style.top = `${Math.max(0, Math.min(y, window.innerHeight - r.height))}px`;
  };
  alca.addEventListener("pointerdown", (ev) => {
    if (ev.button !== 0) return;
    const r = dlg.getBoundingClientRect();
    dx = ev.clientX - r.left;
    dy = ev.clientY - r.top;
    alca.setPointerCapture(ev.pointerId);
    ev.preventDefault();
  });
  alca.addEventListener("pointermove", (ev) => {
    if (alca.hasPointerCapture(ev.pointerId)) mover(ev.clientX - dx, ev.clientY - dy);
  });
  const centralizar = () => { dlg.style.margin = dlg.style.left = dlg.style.top = ""; };
  window.addEventListener("resize", centralizar);
  dlg.addEventListener("close", centralizar);
}

async function abrirPreparo(arquivo?: string) {
  const dlg = $<HTMLDialogElement>("prep");
  if (arquivo) $<HTMLInputElement>("prepArquivo").value = arquivo;
  if (!preparando) {
    prepTela("form");
    $("prepExiste").hidden = true;
    $("prepBotoes").hidden = false;
    // caminhos salvos têm prioridade se ainda existirem; senão, o app procura nos lugares de costume
    const py = $<HTMLInputElement>("prepPython");
    const sc = $<HTMLInputElement>("prepScript");
    const python = localStorage.getItem("pitaya.python") ?? "";
    const script = localStorage.getItem("pitaya.script") ?? "";
    const c = await chamar<ConfigPreparo>("config_preparo", { base: baseAtual(), python, script });
    py.value = c?.python ?? python;
    sc.value = c?.script ?? script;
    // achou tudo sozinho: nem mostra esses campos
    mostrarConfigPreparo(!py.value || !sc.value);
  }
  if (!dlg.open) dlg.showModal();
}

function baseAtual(): string {
  return $<HTMLInputElement>("base").value.trim() || basePadrao;
}

/** 1º passo: confere se a música já existe na biblioteca antes de sobrescrever. */
async function pedirPreparo() {
  const musica = $<HTMLInputElement>("prepArquivo").value.trim().replace(/^"|"$/g, "");
  if (!musica) { prepMsg("Escolha o arquivo da música."); return; }
  if (!EXT_AUDIO.test(musica)) { prepMsg("O arquivo precisa ser MP3, WAV, FLAC, OGG ou M4A."); return; }
  let v: Verificacao;
  try {
    v = await invoke<Verificacao>("verificar_preparo", { musica, base: baseAtual() });
  } catch (e) {
    prepMsg(String(e));
    return;
  }
  if (v.tem_template || v.tem_stems) {
    $("prepExisteTexto").textContent =
      `"${v.titulo}" já existe na biblioteca (${v.pasta}). Preparar de novo substitui o template.json: ` +
      `nomes e fronteiras editados no app se perdem (fica uma cópia em template.json.antes-de-preparar.bak).` +
      (v.tem_stems ? " Os stems já existem: dá para reaproveitar e refazer só a análise." : "");
    $("prepReusar").hidden = !v.tem_stems;
    $("prepExiste").hidden = false;
    $("prepBotoes").hidden = true;
    return;
  }
  await iniciarPreparo(musica, false);
}

async function iniciarPreparo(musica: string, reusar: boolean) {
  const python = $<HTMLInputElement>("prepPython").value.trim();
  const script = $<HTMLInputElement>("prepScript").value.trim();
  localStorage.setItem("pitaya.python", python);
  localStorage.setItem("pitaya.script", script);
  const bpm = Number($<HTMLInputElement>("prepBpm").value) || null;
  const partes = Math.round(Number($<HTMLInputElement>("prepPartes").value)) || null;
  prepMsg("");
  $("prepLog").textContent = "";
  $("prepCancelar").textContent = "Cancelar";
  (document.querySelector(".prep-log") as HTMLDetailsElement).open = false;
  $("prepEtapa").textContent = "Iniciando...";
  mostrarProgresso(0);
  try {
    await invoke("preparar_musica", {
      opcoes: { python, script, musica, base: baseAtual(), bpm, partes, reusar_stems: reusar },
    });
  } catch (e) {
    prepMsg(String(e));
    mostrarConfigPreparo(true); // caminho do Python/script errado: deixa corrigir
    $("prepExiste").hidden = true;
    $("prepBotoes").hidden = false;
    return;
  }
  preparando = true;
  prepInicio = Date.now();
  prepTela("andamento");
  atualizarBotaoPreparar(0);
}

function mostrarProgresso(pct: number) {
  const p = Math.max(0, Math.min(100, pct));
  $("prepBarra").style.width = `${p}%`;
  $("prepPct").textContent = `${Math.floor(p)}%`;
  if (prepInicio) $("prepTempo").textContent = `${fmt((Date.now() - prepInicio) / 1000)} decorridos`;
}

function atualizarBotaoPreparar(pct: number | null) {
  const b = $("preparar");
  b.textContent = pct === null ? "+ Preparar música" : `Preparando… ${Math.floor(pct)}%`;
  b.classList.toggle("ocupado", pct !== null);
}

function iniciarEventosPreparo() {
  void listen<Progresso>("preparo-progresso", (ev) => {
    const { pct, etapa, linha } = ev.payload;
    $("prepEtapa").textContent = etapa;
    mostrarProgresso(pct);
    if (preparando) atualizarBotaoPreparar(pct);
    if (linha) {
      const log = $("prepLog");
      log.textContent = (log.textContent + linha + "\n").split("\n").slice(-200).join("\n");
      log.scrollTop = log.scrollHeight;
    }
  });
  void listen<FimPreparo>("preparo-fim", async (ev) => {
    const f = ev.payload;
    preparando = false;
    prepInicio = 0;
    atualizarBotaoPreparar(null);
    const dlg = $<HTMLDialogElement>("prep");
    if (f.ok && f.pasta) {
      dlg.close();
      $<HTMLInputElement>("prepArquivo").value = "";
      await atualizarBiblioteca();
      await abrirMusica(f.pasta);
      aviso("Música preparada. Confira e renomeie as partes em \"Editar partes\" (Verso, Refrão...).");
    } else if (f.cancelado) {
      prepTela("form");
      $("prepExiste").hidden = true;
      $("prepBotoes").hidden = false;
      aviso("Preparação cancelada.", "aviso");
    } else {
      // deixa o diálogo aberto com o log visível para entender o erro
      $("prepEtapa").textContent = "Deu erro ao preparar a música.";
      (document.querySelector(".prep-log") as HTMLDetailsElement).open = true;
      $("prepCancelar").textContent = "Fechar";
      if (!dlg.open) dlg.showModal();
      aviso(`Erro ao preparar: ${f.erro ?? "veja os detalhes"}`, "erro");
    }
  });

  // arrastar um arquivo de áudio para a janela abre o "Preparar música" já preenchido
  void getCurrentWebview().onDragDropEvent((ev) => {
    if (ev.payload.type !== "drop") return;
    if (ocupadoFaixas) return;
    if ($<HTMLDialogElement>("novas").open) {
      const audios = ev.payload.paths.filter((p) => EXT_AUDIO.test(p));
      void chamar<Sugestao[]>("sugerir_faixas", { arquivos: audios }).then(juntarNovas);
      return;
    }
    const pronta = ev.payload.paths.find((p) => EXT_PITAYA.test(p));
    const arq = ev.payload.paths.find((p) => EXT_AUDIO.test(p));
    if (pronta) void abrirPitaya(pronta);
    else if (arq) void abrirPreparo(arq);
    else if (ev.payload.paths.length) aviso("Arraste um arquivo .pitaya ou de áudio (MP3, WAV, FLAC, OGG).", "aviso");
  });

  $("preparar").addEventListener("click", () => void abrirPreparo());
  $("prepProcurar").addEventListener("click", () => void procurarMusica());
  $("prepArquivo").addEventListener("click", (ev) => {
    if (!(ev.target as HTMLInputElement).value) void procurarMusica();
  });
  tornarArrastavel($<HTMLDialogElement>("prep"), $("prepTopo"));
  $("prepIniciar").addEventListener("click", () => void pedirPreparo());
  $("prepFechar").addEventListener("click", () => $<HTMLDialogElement>("prep").close());
  $("prepVoltar").addEventListener("click", () => { $("prepExiste").hidden = true; $("prepBotoes").hidden = false; });
  $("prepReusar").addEventListener("click", () => void iniciarPreparo($<HTMLInputElement>("prepArquivo").value.trim().replace(/^"|"$/g, ""), true));
  $("prepRefazer").addEventListener("click", () => void iniciarPreparo($<HTMLInputElement>("prepArquivo").value.trim().replace(/^"|"$/g, ""), false));
  $("prepOcultar").addEventListener("click", () => $<HTMLDialogElement>("prep").close());
  $("prepCancelar").addEventListener("click", async () => {
    if (preparando) {
      $("prepEtapa").textContent = "Cancelando...";
      await chamar("cancelar_preparo");
    } else {
      $("prepCancelar").textContent = "Cancelar";
      prepTela("form");
      $("prepExiste").hidden = true;
      $("prepBotoes").hidden = false;
      $<HTMLDialogElement>("prep").close();
    }
  });
}

// ------------------------------------------------------------ pastas
interface Ambiente { versao: string; biblioteca_padrao: string; appimage: boolean }

/** Pasta inicial: a escolhida na instalação quando ela é nova; senão, a última usada no app. */
async function definirBaseInicial(amb: Ambiente | null) {
  const base = $<HTMLInputElement>("base");
  if (amb && !localStorage.getItem("pitaya.base")) base.value = basePadrao = amb.biblioteca_padrao;
  const instalador = await invoke<string | null>("biblioteca_do_instalador").catch(() => null);
  if (instalador && instalador !== localStorage.getItem("pitaya.base.instalador")) {
    localStorage.setItem("pitaya.base.instalador", instalador);
    base.value = instalador;
  }
}

/** Primeira abertura no Linux: sem instalador, é o próprio app que pergunta a pasta das músicas. */
function perguntarBiblioteca(appimage: boolean): Promise<void> {
  const dlg = $<HTMLDialogElement>("primeira");
  const campo = $<HTMLInputElement>("primeiraBase");
  campo.value = baseAtual();
  $("primeiraAtalhoLinha").hidden = !appimage;
  const escolher = async () => {
    const nova = await chamar<string | null>("escolher_biblioteca", { atual: campo.value });
    if (nova) campo.value = nova;
  };
  campo.addEventListener("click", () => void escolher());
  $("primeiraEscolher").addEventListener("click", () => void escolher());
  let pronto = false;
  dlg.addEventListener("close", () => { if (!pronto) dlg.showModal(); }); // Esc não pula a escolha
  dlg.showModal();
  return new Promise((ok) => {
    const botao = $<HTMLButtonElement>("primeiraOk");
    botao.addEventListener("click", async () => {
      botao.disabled = true;
      try {
        const atalho = appimage && $<HTMLInputElement>("primeiraAtalho").checked;
        await invoke("comecar", { base: campo.value, atalho });
      } catch (e) {
        $("primeiraMsg").textContent = String(e);
        return;
      } finally {
        botao.disabled = false;
      }
      $<HTMLInputElement>("base").value = campo.value;
      pronto = true;
      dlg.close();
      ok();
    });
  });
}

/** "Abrir pasta da biblioteca" mostra a pasta no sistema; para trocar de pasta há o "Alterar…". */
function iniciarPastas() {
  const base = $<HTMLInputElement>("base");
  $("abrirBase").title = `Abrir a pasta das músicas no ${GERENCIADOR}`;
  $("menuMostrar").textContent = `Mostrar no ${GERENCIADOR}`;
  document.querySelectorAll(".nome-lixeira").forEach((e) => { e.textContent = LIXEIRA; });
  $("abrirBase").addEventListener("click", () => void chamar("abrir_pasta", { caminho: baseAtual() }));
  $("alterarBase").addEventListener("click", async () => {
    if (preparando) { aviso("Espere a preparação da música terminar antes de trocar de pasta.", "aviso"); return; }
    const nova = await chamar<string | null>("escolher_biblioteca", { atual: baseAtual() });
    if (!nova || nova === base.value) return;
    base.value = nova;
    await atualizarBiblioteca();
  });
  $("menuMostrar").addEventListener("click", () => {
    $("menuItem").hidden = true;
    if (itemMenu) void chamar("abrir_pasta", { caminho: itemMenu.pasta });
  });
}

// ------------------------------------------------------------ arquivo .pitaya
interface ConteudoPitaya { titulo: string; existente: string | null }
const EXT_PITAYA = /\.pitaya$/i;
let ocupadoPitaya = false;

async function exportarPitaya(pasta: string, titulo: string) {
  if (ocupadoPitaya) return;
  ocupadoPitaya = true;
  const b = $<HTMLButtonElement>("exportar");
  b.disabled = true;
  aviso(`Exportando "${titulo}"...`);
  try {
    const salvo = await invoke<string | null>("exportar_pitaya", { pasta, titulo });
    aviso(salvo ? `Música salva em ${salvo}` : "Exportação cancelada.");
  } catch (e) {
    aviso(String(e), "erro");
  } finally {
    b.disabled = false;
    ocupadoPitaya = false;
  }
}

/** Pergunta o que fazer quando a música já está na biblioteca. Vazio = cancelar. */
let responderRepetida: (escolha: string) => void = () => {};
function perguntarRepetida(titulo: string): Promise<string> {
  const dlg = $<HTMLDialogElement>("repetida");
  $("repetidaTexto").textContent = `"${titulo}" já está na biblioteca. O que fazer com o arquivo?`;
  dlg.showModal();
  return new Promise((ok) => { responderRepetida = ok; });
}

async function abrirPitaya(arquivo: string) {
  if (ocupadoPitaya) { aviso("Espere o arquivo .pitaya anterior terminar.", "aviso"); return; }
  ocupadoPitaya = true;
  try {
    const base = baseAtual();
    const c = await invoke<ConteudoPitaya>("verificar_pitaya", { arquivo, base });
    const escolha = c.existente ? await perguntarRepetida(c.titulo) : "nova";
    if (!escolha) return;
    if (escolha === "substituir" && preparando) {
      aviso("Espere a preparação da música terminar antes de substituir.", "aviso");
      return;
    }
    let pasta = c.existente ?? "";
    if (escolha !== "abrir") {
      aviso(`Abrindo "${c.titulo}"...`);
      pasta = await invoke<string>("importar_pitaya", { arquivo, base, substituir: escolha === "substituir" });
    }
    await abrirMusica(pasta);
    await atualizarBiblioteca();
  } catch (e) {
    aviso(String(e), "erro");
  } finally {
    ocupadoPitaya = false;
  }
}

function iniciarPitaya() {
  $("abrirPitaya").addEventListener("click", async () => {
    const arq = await chamar<string | null>("escolher_pitaya");
    if (arq) void abrirPitaya(arq);
  });
  $("exportar").addEventListener("click", () => { if (info) void exportarPitaya(info.pasta, info.titulo); });
  $("menuExportar").addEventListener("click", () => {
    $("menuItem").hidden = true;
    if (itemMenu) void exportarPitaya(itemMenu.pasta, itemMenu.titulo);
  });
  const dlg = $<HTMLDialogElement>("repetida");
  dlg.querySelectorAll("button").forEach((b) => b.addEventListener("click", () => { dlg.close(); responderRepetida(b.value); }));
  // Esc. O evento pode chegar atrasado: se outra pergunta já abriu, não responde por ela
  dlg.addEventListener("close", () => { if (!dlg.open) responderRepetida(""); });
  tornarArrastavel(dlg, $("repetidaTopo"));
  // dois cliques num .pitaya com o programa já aberto
  void listen<string>("abrir-pitaya", (ev) => void abrirPitaya(ev.payload));
}

// -------------------------------------------------------------------- início
window.addEventListener("DOMContentLoaded", () => {
  const base = $<HTMLInputElement>("base");
  base.value = localStorage.getItem("pitaya.base") ?? basePadrao;
  window.addEventListener("focus", () => void conferirBiblioteca());
  $("parar").innerHTML = ICONES.inicio;
  $("voltar5").innerHTML = ICONES.voltar5;
  $("avancar5").innerHTML = ICONES.avancar5;
  $("voltar5").addEventListener("click", () => void pular(-5));
  $("avancar5").addEventListener("click", () => void pular(5));
  $("voltar").innerHTML = ICONES.menu;
  $("voltar").addEventListener("click", () => $("app").classList.remove("player-ativo"));
  if (/Android/i.test(navigator.userAgent)) document.documentElement.classList.add("android");
  else { iniciarEventosPreparo(); iniciarExclusao(); iniciarPitaya(); iniciarPastas(); iniciarSaidas(); iniciarFaixasExtras(); } // no Android o app é só player
  document.addEventListener("input", (ev) => {
    const alvo = ev.target as HTMLElement;
    if (alvo instanceof HTMLInputElement && alvo.type === "range") preencher(alvo);
  });
  preencherTodos();
  $("tocar").addEventListener("click", alternarTocar);
  new ResizeObserver(() => desenharOnda()).observe($("linha"));
  $("parar").addEventListener("click", async () => {
    await chamar("pausar");
    await chamar("ir_para", { segundos: 0 });
  });
  $("metro").addEventListener("click", () => { metroAtivo = !metroAtivo; void enviarMetronomo(); });
  acentoAtivo = localStorage.getItem("pitaya.acento") === "1";
  $("acento").addEventListener("click", () => {
    acentoAtivo = !acentoAtivo;
    localStorage.setItem("pitaya.acento", acentoAtivo ? "1" : "0");
    void enviarAcento();
  });
  $("tempo1Menos").innerHTML = ICONES.esquerda;
  $("tempo1Mais").innerHTML = ICONES.direita;
  $("tempo1Menos").addEventListener("click", () => void moverTempo1(-1));
  $("tempo1Mais").addEventListener("click", () => void moverTempo1(1));
  $("metroVol").addEventListener("input", () => void enviarMetronomo());
  $("masterVol").addEventListener("input", () => void enviarMaster());
  $("guia").addEventListener("click", () => { guiaAtivo = !guiaAtivo; void enviarGuia(); });
  $("guiaVol").addEventListener("input", () => void enviarGuia());
  $("dividir").addEventListener("click", dividirNoCursor);
  $("desfazer").addEventListener("click", () => void desfazer());
  ligarArrasteNaLinha();
  // depois de clicar num botão, tira o foco dele: assim a barra de espaço só toca/pausa
  document.addEventListener("click", (ev) => {
    const b = (ev.target as HTMLElement).closest("button");
    if (b) b.blur();
  });
  window.addEventListener("keydown", (ev) => {
    const alvo = ev.target as HTMLElement;
    if (document.querySelector("dialog[open]")) return;
    if (ev.ctrlKey && !ev.shiftKey && ev.key.toLowerCase() === "z"
        && !(alvo instanceof HTMLInputElement && alvo.type !== "range")) {
      ev.preventDefault();
      void desfazer();
      return;
    }
    if (ev.code === "Space" && alvo.tagName !== "INPUT" && alvo.tagName !== "SELECT" && alvo.tagName !== "BUTTON") {
      ev.preventDefault();
      void alternarTocar();
    }
  });

  setInterval(async () => {
    if (!info) return;
    try {
      ultimoEstado = await invoke<Estado>("estado");
      desenhar();
      // cabo solto ou aparelho desligado: espera o sistema se acertar e tenta de novo
      if (ultimoEstado.saida_caiu) setTimeout(() => void enviarSaidas(), 1000);
    } catch { /* ignora falhas pontuais */ }
  }, 50);

  // a tela de abertura sai quando a lista já está montada
  void (async () => {
    const amb = await invoke<Ambiente>("ambiente").catch(() => null);
    const android = document.documentElement.classList.contains("android");
    if (!android) { iniciarSobre(amb?.versao ?? "", tornarArrastavel); iniciarApoio(tornarArrastavel); }
    const primeiraVez = !WINDOWS && !android && !localStorage.getItem("pitaya.base");
    await definirBaseInicial(amb);
    if (!primeiraVez) await atualizarBiblioteca();
    void invoke("interface_pronta").catch(() => {});
    if (primeiraVez) {
      await perguntarBiblioteca(amb?.appimage ?? false);
      await atualizarBiblioteca();
    }
    // aberto com dois cliques num arquivo .pitaya
    const arq = await invoke<string | null>("arquivo_inicial").catch(() => null);
    if (arq) void abrirPitaya(arq);
  })();
});
