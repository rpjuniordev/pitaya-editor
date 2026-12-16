//! Roteamento: leva cada barra do `Renderer` (um destino de som) ao aparelho e canal certos.
//!
//! O aparelho principal dita o ritmo: a cada bloco dele, o `Roteador` entrega também o trecho
//! dos outros aparelhos, por um `Anel` (fila sem trava). Cada placa tem seu próprio relógio,
//! então o `Leitor` do outro lado acelera ou freia um pouquinho (até 0,5%) para a fila ficar
//! sempre do mesmo tamanho. É isso que impede metrônomo e música de se afastarem.
//! Não depende do cpal, então dá para testar sem placa de som.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

/// Folga da fila dos aparelhos secundários. O principal é atrasado na mesma medida.
pub const FOLGA_S: f64 = 0.05;

// -------------------------------------------------------------------- fila
/// Fila de quadros com um escritor e um leitor, em threads diferentes.
pub struct Anel {
    dados: Vec<AtomicU32>,
    pub canais: usize,
    capacidade: usize,
    /// quadros escritos e lidos desde o começo (só crescem)
    escrito: AtomicUsize,
    lido: AtomicUsize,
}

impl Anel {
    pub fn novo(canais: usize, capacidade: usize) -> Self {
        Anel {
            dados: (0..canais * capacidade).map(|_| AtomicU32::new(0)).collect(),
            canais,
            capacidade,
            escrito: AtomicUsize::new(0),
            lido: AtomicUsize::new(0),
        }
    }

    /// Se a fila encher (aparelho parado), o que não couber é descartado.
    fn escrever(&self, quadros: &[f32]) {
        let w = self.escrito.load(Ordering::Relaxed);
        let livre = self.capacidade - (w - self.lido.load(Ordering::Acquire));
        let n = (quadros.len() / self.canais).min(livre);
        for (k, q) in quadros.chunks_exact(self.canais).take(n).enumerate() {
            let base = (w + k) % self.capacidade * self.canais;
            for (c, v) in q.iter().enumerate() {
                self.dados[base + c].store(v.to_bits(), Ordering::Relaxed);
            }
        }
        self.escrito.store(w + n, Ordering::Release);
    }

    #[cfg(test)]
    pub fn fila(&self) -> usize {
        self.escrito.load(Ordering::Relaxed) - self.lido.load(Ordering::Relaxed)
    }

    fn amostra(&self, quadro: usize, canal: usize) -> f32 {
        f32::from_bits(self.dados[quadro % self.capacidade * self.canais + canal].load(Ordering::Relaxed))
    }
}

/// Lado do aparelho secundário: lê a fila na velocidade que mantém a folga constante.
pub struct Leitor {
    anel: Arc<Anel>,
    /// quadros da fila por quadro de saída, se os relógios fossem perfeitos
    passo: f64,
    folga: f64,
    media: f64,
    frac: f64,
    enchendo: bool,
}

impl Leitor {
    pub fn novo(anel: Arc<Anel>, taxa_principal: f64, taxa: f64) -> Self {
        let folga = FOLGA_S * taxa_principal;
        Leitor { anel, passo: taxa_principal / taxa, folga, media: folga, frac: 0.0, enchendo: true }
    }

    pub fn ler(&mut self, saida: &mut [f32]) {
        saida.fill(0.0);
        let escrito = self.anel.escrito.load(Ordering::Acquire);
        let mut lido = self.anel.lido.load(Ordering::Relaxed);
        let disponivel = (escrito - lido) as f64;
        if self.enchendo && disponivel < self.folga {
            return;
        }
        if self.enchendo || disponivel > self.folga * 3.0 {
            // começo, ou volta depois de um engasgo: pula direto para a folga certa
            lido = escrito - self.folga as usize;
            self.media = self.folga;
            self.frac = 0.0;
            self.enchendo = false;
        } else {
            self.media += (disponivel - self.media) * 0.01;
        }
        let erro = (self.media - self.folga) / self.folga;
        let passo = self.passo * (1.0 + (erro * 0.01).clamp(-0.005, 0.005));
        for quadro in saida.chunks_exact_mut(self.anel.canais) {
            if lido + 1 >= escrito {
                self.enchendo = true; // fila acabou: silêncio até encher de novo
                break;
            }
            for (c, v) in quadro.iter_mut().enumerate() {
                let (a, b) = (self.anel.amostra(lido, c), self.anel.amostra(lido + 1, c));
                *v = a + (b - a) * self.frac as f32;
            }
            self.frac += passo;
            lido += self.frac as usize;
            self.frac = self.frac.fract();
        }
        self.anel.lido.store(lido.min(escrito), Ordering::Release);
    }
}

// --------------------------------------------------------------- roteador
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Destino {
    /// 0 = principal; os outros na ordem de `Roteador::novo`
    pub aparelho: usize,
    /// primeiro canal (a partir de 0)
    pub canal: usize,
    /// true = um canal só (esquerda + direita somadas)
    pub mono: bool,
}

struct Barra {
    /// None = saída que não existe mais: fica muda, nunca vaza para outra saída
    destino: Option<Destino>,
    atraso: Vec<f32>,
    pos: usize,
}

struct Aparelho {
    canais: usize,
    buf: Vec<f32>,
    anel: Option<Arc<Anel>>,
}

pub struct Roteador {
    barras: Vec<Barra>,
    aparelhos: Vec<Aparelho>,
}

impl Roteador {
    /// `atrasos`: quadros de atraso de cada aparelho (o primeiro é o principal).
    pub fn novo(
        canais_principal: usize,
        secundarios: Vec<Arc<Anel>>,
        destinos: &[Option<Destino>],
        atrasos: &[usize],
    ) -> Self {
        let mut aparelhos = vec![Aparelho { canais: canais_principal, buf: Vec::with_capacity(32768), anel: None }];
        aparelhos.extend(secundarios.into_iter().map(|a| Aparelho {
            canais: a.canais,
            buf: Vec::with_capacity(32768),
            anel: Some(a),
        }));
        let barras = destinos
            .iter()
            .map(|d| {
                let n = d.and_then(|d| atrasos.get(d.aparelho).copied()).unwrap_or(0);
                Barra { destino: *d, atraso: vec![0.0; n * 2], pos: 0 }
            })
            .collect();
        Roteador { barras, aparelhos }
    }

    pub fn barras(&self) -> usize {
        self.barras.len()
    }

    /// `som`: barras estéreo intercaladas, como saem do `Renderer`. Devolve o bloco do principal.
    pub fn processar(&mut self, som: &[f32]) -> &[f32] {
        let nb = self.barras.len();
        let quadros = som.len() / (2 * nb);
        for a in &mut self.aparelhos {
            a.buf.clear();
            a.buf.resize(quadros * a.canais, 0.0);
        }
        for (b, barra) in self.barras.iter_mut().enumerate() {
            let Some(d) = barra.destino else { continue };
            let ap = &mut self.aparelhos[d.aparelho];
            for q in 0..quadros {
                let i = (q * nb + b) * 2;
                let (mut l, mut r) = (som[i], som[i + 1]);
                if !barra.atraso.is_empty() {
                    std::mem::swap(&mut l, &mut barra.atraso[barra.pos]);
                    std::mem::swap(&mut r, &mut barra.atraso[barra.pos + 1]);
                    barra.pos = (barra.pos + 2) % barra.atraso.len();
                }
                let c = q * ap.canais + d.canal;
                if d.mono || ap.canais == 1 {
                    ap.buf[c] += (l + r) * 0.5;
                } else {
                    ap.buf[c] += l;
                    ap.buf[c + 1] += r;
                }
            }
        }
        for a in &mut self.aparelhos {
            for v in &mut a.buf {
                *v = v.clamp(-1.0, 1.0);
            }
            if let Some(anel) = &a.anel {
                anel.escrever(&a.buf);
            }
        }
        &self.aparelhos[0].buf
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const fn d(aparelho: usize, canal: usize, mono: bool) -> Option<Destino> {
        Some(Destino { aparelho, canal, mono })
    }

    #[test]
    fn separa_esquerda_e_direita_na_mesma_saida() {
        // barra 0 (música) na direita, barra 1 (metrônomo) na esquerda
        let mut r = Roteador::novo(2, vec![], &[d(0, 1, true), d(0, 0, true)], &[0]);
        let saida = r.processar(&[0.2, 0.4, 0.5, 0.5, 0.0, 0.0, 0.1, 0.1]).to_vec();
        assert!((saida[0] - 0.5).abs() < 1e-6 && (saida[1] - 0.3).abs() < 1e-6, "{saida:?}");
        assert!((saida[2] - 0.1).abs() < 1e-6 && saida[3] == 0.0);
    }

    #[test]
    fn canais_3_e_4_da_mesma_placa_e_limite() {
        let mut r = Roteador::novo(4, vec![], &[d(0, 0, false), d(0, 2, false), d(0, 0, false)], &[0]);
        assert_eq!(r.processar(&[0.8, -0.8, 0.3, 0.4, 0.8, -0.8]), [1.0, -1.0, 0.3, 0.4]);
        // placa mono: média
        let mut r = Roteador::novo(1, vec![], &[d(0, 0, false)], &[0]);
        assert_eq!(r.processar(&[0.2, 0.6]), [0.4]);
    }

    #[test]
    fn saida_que_sumiu_fica_muda_e_nao_vaza() {
        let mut r = Roteador::novo(2, vec![], &[d(0, 0, false), None], &[0]);
        assert_eq!(r.processar(&[0.1, 0.1, 0.9, 0.9]), [0.1, 0.1]);
    }

    #[test]
    fn atraso_em_quadros() {
        let mut r = Roteador::novo(2, vec![], &[d(0, 0, false)], &[3]);
        let mut tudo = r.processar(&[1.0, 0.5, 0.0, 0.0]).to_vec();
        tudo.extend_from_slice(r.processar(&[0.0; 6]));
        assert_eq!(tudo, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.5, 0.0, 0.0]);
    }

    /// Duas placas com relógios diferentes por 10 minutos: a fila não pode esvaziar nem crescer,
    /// e o som do secundário tem de ficar a ~50 ms do principal o tempo todo.
    #[test]
    fn relogios_diferentes_nao_se_afastam() {
        for (taxa, desvio) in [(48000.0, 1.0003), (48000.0, 0.9997), (44100.0, 1.0002)] {
            let anel = Arc::new(Anel::novo(2, 48000));
            let mut r = Roteador::novo(2, vec![Arc::clone(&anel)], &[d(1, 0, false)], &[0, 0]);
            let mut l = Leitor::novo(Arc::clone(&anel), 48000.0, taxa);
            let (bloco, mut bloco_sec) = (480usize, vec![0.0f32; 2 * (taxa / 100.0) as usize]);
            let (mut t_main, mut t_sec) = (0.0f64, 0.004f64);
            let mut n = 0u64;
            let mut engasgos = 0;
            let mut faixa = (f64::MAX, 0.0f64);
            while t_main < 600.0 {
                if t_main <= t_sec {
                    // rampa lenta: o valor diz em que instante o quadro foi gerado
                    let som: Vec<f32> = (0..bloco).flat_map(|k| {
                        let v = ((n + k as u64) % 48000) as f32 / 48000.0;
                        [v, v]
                    }).collect();
                    r.processar(&som);
                    n += bloco as u64;
                    t_main += 0.01;
                } else {
                    l.ler(&mut bloco_sec);
                    t_sec += 0.01 * desvio;
                    if t_sec > 1.0 {
                        engasgos += l.enchendo as u32;
                        let fila = (n as usize - anel.lido.load(Ordering::Relaxed)) as f64 / 48000.0;
                        faixa = (faixa.0.min(fila), faixa.1.max(fila));
                    }
                }
            }
            assert_eq!(engasgos, 0, "taxa {taxa} desvio {desvio}");
            assert!(faixa.0 > 0.025 && faixa.1 < 0.065, "taxa {taxa} desvio {desvio}: {faixa:?}");
        }
    }

    #[test]
    fn leitor_espera_encher_e_se_recupera_de_parada() {
        let anel = Arc::new(Anel::novo(1, 48000));
        let mut l = Leitor::novo(Arc::clone(&anel), 48000.0, 48000.0);
        let mut s = vec![9.0; 480];
        anel.escrever(&vec![0.5; 480]);
        l.ler(&mut s);
        assert!(s.iter().all(|&v| v == 0.0), "ainda enchendo");
        anel.escrever(&vec![0.5; 2400]);
        l.ler(&mut s);
        assert!(s.iter().all(|&v| v == 0.5));
        // principal parado: acaba em silêncio, sem travar
        for _ in 0..10 {
            l.ler(&mut s);
        }
        assert!(l.enchendo && s[479] == 0.0);
        // secundário parado: a fila enche sem estourar e depois volta para a folga
        for _ in 0..200 {
            anel.escrever(&vec![0.25; 480]);
        }
        l.ler(&mut s);
        assert!(s.iter().all(|&v| v == 0.25));
        let fila = anel.escrito.load(Ordering::Relaxed) - anel.lido.load(Ordering::Relaxed);
        assert!(fila <= 2400, "{fila}");
    }
}
