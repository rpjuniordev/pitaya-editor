<p align="center"><img src="public/splash.jpg" width="800" alt="Pitaya Editor, por Rpjunior"></p>

# Pitaya Editor

Programa para **ensaiar e tocar ao vivo** com as faixas da música separadas, metrônomo e uma voz que avisa a próxima parte. É gratuito, de código aberto e todo em português.

> **Aviso de autoria:** Pitaya © 2026 Ronaldo Jr (rpjuniordev). A versão oficial e gratuita
> está só em **[github.com/rpjuniordev/pitaya-editor](https://github.com/rpjuniordev/pitaya-editor)**. Se te cobraram pelo Pitaya, você pagou por algo gratuito.

Para levar as músicas prontas no celular, use o [Pitaya Player](../../../pitaya-player) (Android).

## O que ele faz

- **Prepara a música** a partir de um arquivo de áudio: separa bateria, baixo, voz e outros instrumentos, encontra o BPM e sugere as partes.
- **Mixer**: volume, solo e mudo em cada faixa, mais um volume geral.
- **Faixas extras**: separou o sax, os metais ou as cordas em outro programa? Ponha na música com "+ Adicionar faixa"; o Pitaya acerta o tempo e tira esse som da faixa Outros.
- **Metrônomo** alinhado à música, com contagem inicial e ajuste do tempo 1.
- **Voz guia** que anuncia a próxima parte (verso, refrão, ponte...) e fala a contagem de entrada.
- **Editor de partes**: renomear, dividir, juntar e arrastar.
- **Saída de cada som**: por exemplo, metrônomo e voz guia só para os músicos.
- **Arquivo `.pitaya`**: a música inteira num arquivo só, para levar a outro PC ou ao celular.

## Telas

**A música aberta**, com as partes, o volume geral e as faixas separadas:

![Música aberta no Pitaya Editor, com as partes coloridas e o volume de cada faixa](docs/musica.png)

**Editar partes**: nome e começo de cada parte da música:

![Lista de partes da música, com botões para mover, juntar e ouvir](docs/partes.png)

**Preparar música**: escolha o arquivo e o Pitaya faz o resto:

![Janela Preparar música, com o campo do arquivo e os campos opcionais de BPM e número de partes](docs/preparar.png)

**Tela inicial**, com a biblioteca:

![Tela inicial do Pitaya Editor, com a biblioteca à esquerda](docs/inicio.png)

## Instalar no Windows

1. Abra a página de [downloads](../../releases/latest) e baixe o arquivo que termina em `x64-setup.exe`.
2. Abra o arquivo e siga os passos.

O instalador não tem assinatura digital paga, então o Windows pode mostrar um aviso azul. Se você baixou daqui, clique em **Mais informações** e depois em **Executar assim mesmo**.

Abrir e tocar arquivos `.pitaya` já funciona assim. Para preparar músicas novas, faça também o passo abaixo.

### Para preparar músicas novas

A separação das faixas usa Python e [Demucs](https://github.com/adefossez/demucs), que são instalados à parte, uma vez só:

1. Instale o [Python 3.12](https://www.python.org/downloads/windows/).
2. Abra o PowerShell (sem ser como administrador) e rode, um por vez:

```powershell
py -3.12 -m venv "$HOME\pitaya-env"
```

```powershell
& "$HOME\pitaya-env\Scripts\python.exe" -m pip install torch torchaudio --index-url https://download.pytorch.org/whl/cpu
```

```powershell
& "$HOME\pitaya-env\Scripts\python.exe" -m pip install demucs librosa soundfile
```

O Pitaya encontra essa pasta sozinho. Na primeira música é preciso internet, para baixar o modelo de separação. Tudo roda no seu computador, usando o processador, e pode levar alguns minutos por música.

## Linux

O código é o mesmo para Windows e Linux. Na página de [versões](../../releases), baixe o arquivo que termina em `.AppImage` da versão mais nova que tiver um, permita a execução nas propriedades do arquivo e abra.

## Compilar

Precisa de [Node.js](https://nodejs.org), [Rust](https://rustup.rs) e dos [pré-requisitos do Tauri 2](https://tauri.app/start/prerequisites/).

```powershell
npm install
npm run tauri dev
npm run tauri build
```

| Pasta | O que tem |
|---|---|
| `src-tauri/src` | motor em Rust: mixer, saída de som, biblioteca, arquivo `.pitaya` |
| `src` e `index.html` | tela, em TypeScript |
| `analise` | script Python que prepara a música |

## Direitos autorais das músicas

Nenhuma música acompanha o Pitaya. Use apenas músicas que você tem o direito de usar.

## Apoie o Pitaya

O Pitaya é gratuito e sempre vai ser. Se ele te ajudou, você pode apoiar o desenvolvimento
com qualquer valor pelo Pix, no botão **Apoie o Pitaya** (no fim da barra lateral, logo abaixo de
"Sobre o Pitaya Editor") ou na tela **Sobre**. É voluntário e não libera nenhuma função extra: é só um obrigado.

## Licença

[MIT](LICENSE), por Rpjunior. Os projetos usados estão em [CREDITOS.md](CREDITOS.md).

Vozes guia: Rpjunior. Os áudios (`src-tauri/vozes`) ficam fora da licença MIT do código.
