// Janela "Sobre o Pitaya Editor": versão, autor, licença (LICENSE) e créditos (CREDITOS.md).
import { invoke } from "@tauri-apps/api/core";
import CREDITOS from "../CREDITOS.md?raw";
import LICENCA from "../LICENSE?raw";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

function elemento(tag: string, filhos: (Node | string)[] = []): HTMLElement {
  const el = document.createElement(tag);
  el.append(...filhos);
  return el;
}

/** `código` e links de um trecho de texto. */
function trecho(texto: string): (Node | string)[] {
  return texto.split(/(`[^`]+`|https:\/\/[^\s|)]+[^\s|).,;])/).filter(Boolean).map((p) => {
    if (p.startsWith("`") && p.length > 2) return elemento("code", [p.slice(1, -1)]);
    if (!p.startsWith("https://")) return p;
    const a = elemento("a", [p.replace("https://", "")]) as HTMLAnchorElement;
    a.href = p;
    return a;
  });
}

/** Só o que o CREDITOS.md usa: títulos, parágrafos e tabelas. */
function montarMarkdown(md: string): HTMLElement[] {
  return md.replace(/\r/g, "").split(/\n{2,}/).map((b) => b.trim()).filter(Boolean).map((bloco) => {
    const titulo = /^(#+) (.+)$/.exec(bloco);
    if (titulo) return elemento(titulo[1].length === 1 ? "h3" : "h4", [titulo[2]]);
    if (!bloco.startsWith("|")) return elemento("p", trecho(bloco.replace(/\n/g, " ")));
    const linhas = bloco.split("\n").filter((l) => !/^\|[-| ]+\|$/.test(l));
    return elemento("table", linhas.map((l, i) =>
      elemento("tr", l.slice(1, -1).split("|").map((c) => elemento(i ? "td" : "th", trecho(c.trim()))))));
  });
}

export function iniciarSobre(versao: string, tornarArrastavel: (dlg: HTMLDialogElement, alca: HTMLElement) => void) {
  const dlg = $<HTMLDialogElement>("sobre");
  const texto = $("sobreTexto");
  const abas = { licenca: $("abaLicenca"), creditos: $("abaCreditos") };
  $("sobreVersao").textContent = versao;
  const mostrar = (qual: keyof typeof abas) => {
    for (const [nome, b] of Object.entries(abas)) {
      b.classList.toggle("on", nome === qual);
      b.setAttribute("aria-selected", String(nome === qual));
    }
    $("sobreMsg").textContent = "";
    texto.replaceChildren(...(qual === "licenca" ? [elemento("pre", [LICENCA])] : montarMarkdown(CREDITOS)));
    texto.scrollTop = 0;
  };
  abas.licenca.addEventListener("click", () => mostrar("licenca"));
  abas.creditos.addEventListener("click", () => mostrar("creditos"));
  // os links abrem no navegador, nunca dentro da janela do Pitaya
  texto.addEventListener("click", (ev) => {
    const a = (ev.target as HTMLElement).closest("a");
    if (!a) return;
    ev.preventDefault();
    invoke("abrir_link", { url: a.getAttribute("href") }).catch((e) => { $("sobreMsg").textContent = String(e); });
  });
  texto.addEventListener("auxclick", (ev) => ev.preventDefault());
  $("sobreSite").addEventListener("click", () => {
    invoke("abrir_site").catch((e) => { $("sobreMsg").textContent = String(e); });
  });
  $("sobreFechar").addEventListener("click", () => dlg.close());
  $("abrirSobre").addEventListener("click", () => { mostrar("licenca"); dlg.showModal(); });
  tornarArrastavel(dlg, $("sobreTopo"));
}
