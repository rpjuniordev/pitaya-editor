# Créditos

O Pitaya Editor é de Rpjunior e usa a licença MIT (veja `LICENSE`).
Ele só existe por causa dos projetos abaixo. Cada um continua sob a própria licença.

## Principais

| Projeto | Origem | Licença |
|---|---|---|
| Tauri e plugins oficiais | https://tauri.app | MIT ou Apache-2.0 |
| Symphonia (leitura de áudio) | https://github.com/pdeljanov/Symphonia | MPL-2.0 |
| flacenc (gravação das faixas extras em FLAC) | https://github.com/yotarok/flacenc-rs | Apache-2.0 |
| zip | https://github.com/zip-rs/zip2 | MIT |
| serde e serde_json | https://serde.rs | MIT ou Apache-2.0 |
| cpal (saída de som) | https://github.com/RustAudio/cpal | Apache-2.0 |
| libpulse-binding (saída de som no Linux) | https://github.com/jnqnfe/pulse-binding-rust | MIT ou Apache-2.0 |
| trash (Lixeira) | https://github.com/Byron/trash-rs | MIT |
| winreg | https://github.com/gentoo90/winreg-rs | MIT |
| qrcode-generator 2.0.4 (desenho do QR Code Pix), © Kazuhiko Arase | https://github.com/kazuhikoarase/qrcode-generator | MIT |
| Vite e TypeScript (só para compilar) | https://vite.dev e https://www.typescriptlang.org | MIT e Apache-2.0 |

## Fontes e vozes

| Item | Origem | Licença |
|---|---|---|
| Poppins | https://github.com/itfoundry/Poppins | SIL OFL 1.1 (texto em `src/fonts/LICENSE-Poppins.txt`) |
| Roboto Mono | https://github.com/googlefonts/robotomono | SIL OFL 1.1 (texto em `src/fonts/LICENSE-RobotoMono.txt`) |
| Vozes guia (`src-tauri/vozes`) | Rpjunior | do autor; os áudios ficam fora da licença MIT do código |

## Preparo das músicas (Python)

O Editor usa estes projetos para separar e analisar as músicas. Eles ficam instalados
à parte, no computador, e não vão dentro do instalador do Windows.

| Projeto | Origem | Licença |
|---|---|---|
| Demucs | https://github.com/adefossez/demucs | MIT |
| PyTorch | https://pytorch.org | BSD-3-Clause e outras permissivas |
| torchaudio | https://github.com/pytorch/audio | BSD |
| librosa | https://librosa.org | ISC |
| NumPy | https://numpy.org | BSD-3-Clause e outras permissivas |
| SciPy | https://scipy.org | BSD-3-Clause |
| soundfile | https://github.com/bastibe/python-soundfile | BSD-3-Clause |
| numba e llvmlite | https://numba.pydata.org | BSD-2-Clause (llvmlite também Apache-2.0 com exceção LLVM) |
| scikit-learn | https://scikit-learn.org | BSD-3-Clause |
| julius, einops | instalados pelo Demucs | MIT |
| safetensors, huggingface_hub, sphn | instalados pelo Demucs | Apache-2.0 |
| soxr | https://github.com/dofuuz/python-soxr | LGPL-2.1 ou posterior |
| lameenc | https://github.com/chrisstaite/lameenc | LGPL-3.0 ou posterior |
| tqdm | https://github.com/tqdm/tqdm | MPL-2.0 e MIT |
| certifi | https://github.com/certifi/python-certifi | MPL-2.0 |

Se um dia esse ambiente Python for distribuído junto com o app, é preciso incluir os textos
das licenças e cumprir as condições da LGPL (`soxr` e `lameenc`).

## Versão para Linux (AppImage)

No Linux o som sai pelo PulseAudio/PipeWire, com `libpulse-binding` e `libpulse-sys`
(MIT ou Apache-2.0). O AppImage leva junto bibliotecas do sistema, como WebKitGTK, GTK, GLib,
GStreamer, libsoup e libpulse. A maioria é LGPL-2.1 ou posterior, e as outras usam licenças
livres (MIT, BSD, Zlib). Elas vão sem modificação, em arquivos separados (`usr/lib` dentro do
AppImage), e podem ser trocadas por outras versões. O código-fonte está nos sites desses
projetos e nos repositórios das distribuições Linux.

## Componentes MPL-2.0

Estes componentes são usados sem modificação, e o código-fonte deles está em https://crates.io:
`cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext`, `selectors`, `symphonia`, `symphonia-bundle-flac`, `symphonia-bundle-mp3`, `symphonia-codec-pcm`, `symphonia-codec-vorbis`, `symphonia-core`, `symphonia-format-ogg`, `symphonia-format-riff`, `symphonia-metadata`, `symphonia-utils-xiph`.

## Todas as bibliotecas Rust

Versão para Windows, conforme o `Cargo.lock`. São 268 pacotes, todos disponíveis em https://crates.io.

| Pacote | Versão | Licença |
|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| aho-corasick | 1.1.5 | Unlicense OR MIT |
| alloc-no-stdlib | 3.0.0 | BSD-3-Clause |
| alloc-stdlib | 0.3.0 | BSD-3-Clause |
| anyhow | 1.0.105 | MIT OR Apache-2.0 |
| arrayvec | 0.7.9 | MIT OR Apache-2.0 |
| autocfg | 1.5.2 | Apache-2.0 OR MIT |
| base64 | 0.23.1 | MIT OR Apache-2.0 |
| bit-set | 0.11.1 | Apache-2.0 OR MIT |
| bit-vec | 0.10.2 | Apache-2.0 OR MIT |
| bitflags | 1.3.2 | MIT/Apache-2.0 |
| bitflags | 2.13.2 | MIT OR Apache-2.0 |
| block-buffer | 0.12.2 | MIT OR Apache-2.0 |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 |
| brotli | 9.1.5 | BSD-3-Clause AND MIT |
| brotli-decompressor | 6.4.2 | BSD-3-Clause/MIT |
| built | 0.7.7 | MIT |
| bumpalo | 3.20.4 | MIT OR Apache-2.0 |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT |
| byteorder | 1.5.1 | Unlicense OR MIT |
| bytes | 1.12.2 | MIT |
| camino | 1.2.6 | MIT OR Apache-2.0 |
| cargo-platform | 0.3.3 | MIT OR Apache-2.0 |
| cargo_metadata | 0.23.1 | MIT |
| cfb | 0.14.0 | MIT |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| const-oid | 0.10.3 | Apache-2.0 OR MIT |
| constant_time_eq | 0.6.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| cookie | 0.18.4 | MIT OR Apache-2.0 |
| core_detect | 1.0.0 | MIT/Apache-2.0 |
| cpal | 0.15.3 | Apache-2.0 |
| cpufeatures | 0.3.2 | MIT OR Apache-2.0 |
| crc | 3.4.0 | MIT OR Apache-2.0 |
| crc-catalog | 2.5.0 | MIT OR Apache-2.0 |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 |
| crypto-common | 0.2.2 | MIT OR Apache-2.0 |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 |
| cssparser | 0.38.0 | MPL-2.0 |
| cssparser-macros | 0.7.1 | MPL-2.0 |
| ctor | 1.0.14 | Apache-2.0 OR MIT |
| darling | 0.24.1 | MIT |
| darling_core | 0.24.1 | MIT |
| darling_macro | 0.24.1 | MIT |
| dasp_sample | 0.11.0 | MIT OR Apache-2.0 |
| deranged | 0.5.9 | MIT OR Apache-2.0 |
| derive_more | 2.1.1 | MIT |
| derive_more-impl | 2.1.1 | MIT |
| digest | 0.11.3 | MIT OR Apache-2.0 |
| digest | 0.10.7 | MIT OR Apache-2.0 |
| dirs | 7.0.0 | MIT OR Apache-2.0 |
| dirs-sys | 0.5.0 | MIT OR Apache-2.0 |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 |
| dom_query | 0.30.0 | MIT |
| dpi | 0.1.2 | Apache-2.0 AND MIT |
| dtoa | 1.0.11 | MIT OR Apache-2.0 |
| dtoa-short | 0.3.5 | MPL-2.0 |
| dunce | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| dyn-clone | 1.0.20 | MIT OR Apache-2.0 |
| encoding_rs | 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| equivalent | 1.0.3 | Apache-2.0 OR MIT |
| erased-serde | 0.4.11 | MIT OR Apache-2.0 |
| extended | 0.1.0 | MIT |
| fastrand | 2.5.0 | Apache-2.0 OR MIT |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 |
| flacenc | 0.5.1 | Apache-2.0 |
| flate2 | 1.1.11 | MIT OR Apache-2.0 |
| fnv | 1.0.7 | Apache-2.0 / MIT |
| foldhash | 0.2.0 | Zlib |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 |
| generic-array | 0.14.7 | MIT |
| getrandom | 0.3.4 | MIT OR Apache-2.0 |
| getrandom | 0.4.4 | MIT OR Apache-2.0 |
| glob | 0.3.4 | MIT OR Apache-2.0 |
| hash32 | 0.3.1 | MIT OR Apache-2.0 |
| hashbrown | 0.12.3 | MIT OR Apache-2.0 |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 |
| heapless | 0.8.0 | MIT OR Apache-2.0 |
| heck | 0.5.0 | MIT OR Apache-2.0 |
| html5ever | 0.40.1 | MIT OR Apache-2.0 |
| http | 1.6.0 | MIT OR Apache-2.0 |
| hybrid-array | 0.4.16 | MIT OR Apache-2.0 |
| ico | 0.6.0 | MIT |
| icu_collections | 2.4.0 | Unicode-3.0 |
| icu_locale_core | 2.4.0 | Unicode-3.0 |
| icu_normalizer | 2.4.0 | Unicode-3.0 |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 |
| icu_properties | 2.4.0 | Unicode-3.0 |
| icu_properties_data | 2.4.0 | Unicode-3.0 |
| icu_provider | 2.4.0 | Unicode-3.0 |
| ident_case | 1.0.1 | MIT/Apache-2.0 |
| idna | 1.1.0 | MIT OR Apache-2.0 |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT |
| indexmap | 1.9.3 | Apache-2.0 OR MIT |
| indexmap | 2.15.0 | Apache-2.0 OR MIT |
| infer | 0.22.0 | MIT |
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| json-patch | 5.0.0 | MIT/Apache-2.0 |
| jsonptr | 0.8.2 | MIT OR Apache-2.0 |
| keyboard-types | 0.8.3 | MIT OR Apache-2.0 |
| lazy_static | 1.5.1 | MIT OR Apache-2.0 |
| libc | 0.2.191 | MIT OR Apache-2.0 |
| litemap | 0.8.3 | Unicode-3.0 |
| lock_api | 0.4.14 | MIT OR Apache-2.0 |
| log | 0.4.35 | MIT OR Apache-2.0 |
| markup5ever | 0.40.0 | MIT OR Apache-2.0 |
| md-5 | 0.10.6 | MIT OR Apache-2.0 |
| memchr | 2.8.4 | Unlicense OR MIT |
| mime | 0.3.18 | MIT OR Apache-2.0 |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| mio | 1.2.6 | MIT |
| muda | 0.22.2 | Apache-2.0 OR MIT |
| multiversion_no_op | 1.0.0 | Apache-2.0 OR MIT |
| new_debug_unreachable | 1.0.6 | MIT |
| num-conv | 0.2.2 | MIT OR Apache-2.0 |
| num-traits | 0.2.19 | MIT OR Apache-2.0 |
| open | 5.4.5 | MIT |
| option-ext | 0.2.0 | MPL-2.0 |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 |
| phf | 0.14.0 | MIT |
| phf_generator | 0.14.0 | MIT |
| phf_macros | 0.14.0 | MIT |
| phf_shared | 0.14.0 | MIT |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT |
| plist | 1.10.5 | MIT |
| png | 0.18.1 | MIT OR Apache-2.0 |
| potential_utf | 0.1.6 | Unicode-3.0 |
| powerfmt | 0.2.1 | MIT OR Apache-2.0 |
| precomputed-hash | 0.1.1 | MIT |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| quick-xml | 0.42.0 | MIT |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib |
| regex | 1.13.2 | MIT OR Apache-2.0 |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 |
| rfd | 0.18.0 | MIT |
| rustc-hash | 2.1.4 | Apache-2.0 OR MIT |
| rustversion | 1.0.23 | MIT OR Apache-2.0 |
| same-file | 1.0.6 | Unlicense/MIT |
| schemars | 0.8.22 | MIT |
| schemars_derive | 0.8.22 | MIT |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| selectors | 0.41.0 | MPL-2.0 |
| semver | 1.0.28 | MIT OR Apache-2.0 |
| seq-macro | 0.3.6 | MIT OR Apache-2.0 |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde-untagged | 0.1.9 | MIT OR Apache-2.0 |
| serde_core | 1.0.230 | MIT OR Apache-2.0 |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 |
| serde_derive_internals | 0.29.1 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| serde_repr | 0.1.21 | MIT OR Apache-2.0 |
| serde_spanned | 1.1.3 | MIT OR Apache-2.0 |
| serde_with | 3.25.0 | MIT OR Apache-2.0 |
| serde_with_macros | 3.25.0 | MIT OR Apache-2.0 |
| serialize-to-javascript | 0.1.2 | MIT OR Apache-2.0 |
| serialize-to-javascript-impl | 0.1.2 | MIT OR Apache-2.0 |
| servo_arc | 0.5.0 | MIT OR Apache-2.0 |
| sha2 | 0.11.3 | MIT OR Apache-2.0 |
| simd-adler32 | 0.3.10 | MIT |
| simdutf8 | 0.1.5 | MIT OR Apache-2.0 |
| siphasher | 1.0.5 | MIT OR Apache-2.0 |
| smallvec | 1.16.6 | MIT OR Apache-2.0 |
| socket2 | 0.6.7 | MIT OR Apache-2.0 |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 |
| string_cache | 0.11.0 | MIT OR Apache-2.0 |
| strsim | 0.11.1 | MIT |
| symphonia | 0.5.5 | MPL-2.0 |
| symphonia-bundle-flac | 0.5.5 | MPL-2.0 |
| symphonia-bundle-mp3 | 0.5.5 | MPL-2.0 |
| symphonia-codec-pcm | 0.5.5 | MPL-2.0 |
| symphonia-codec-vorbis | 0.5.5 | MPL-2.0 |
| symphonia-core | 0.5.5 | MPL-2.0 |
| symphonia-format-ogg | 0.5.5 | MPL-2.0 |
| symphonia-format-riff | 0.5.5 | MPL-2.0 |
| symphonia-metadata | 0.5.5 | MPL-2.0 |
| symphonia-utils-xiph | 0.5.5 | MPL-2.0 |
| syn | 2.0.119 | MIT OR Apache-2.0 |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| synstructure | 0.14.0 | MIT |
| tao | 0.38.0 | Apache-2.0 |
| tauri | 2.13.1 | Apache-2.0 OR MIT |
| tauri-codegen | 2.8.1 | Apache-2.0 OR MIT |
| tauri-macros | 2.8.1 | Apache-2.0 OR MIT |
| tauri-plugin-dialog | 2.9.0 | Apache-2.0 OR MIT |
| tauri-plugin-fs | 2.8.0 | Apache-2.0 OR MIT |
| tauri-plugin-opener | 2.7.3 | Apache-2.0 OR MIT |
| tauri-plugin-single-instance | 2.5.5 | Apache-2.0 OR MIT |
| tauri-runtime | 2.13.1 | Apache-2.0 OR MIT |
| tauri-runtime-wry | 2.14.0 | Apache-2.0 OR MIT |
| tauri-utils | 2.11.1 | Apache-2.0 OR MIT |
| tendril | 0.5.1 | MIT OR Apache-2.0 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |
| time | 0.3.55 | MIT OR Apache-2.0 |
| time-core | 0.1.9 | MIT OR Apache-2.0 |
| time-macros | 0.2.32 | MIT OR Apache-2.0 |
| tinystr | 0.8.5 | Unicode-3.0 |
| tokio | 1.54.2 | MIT |
| toml | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_datetime | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_parser | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_writer | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| tracing | 0.1.45 | MIT |
| tracing-attributes | 0.1.32 | MIT |
| tracing-core | 0.1.37 | MIT |
| trash | 5.4.2 | MIT |
| typed-path | 0.13.0 | MIT OR Apache-2.0 |
| typeid | 1.0.3 | MIT OR Apache-2.0 |
| typenum | 1.20.1 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-segmentation | 1.14.0 | MIT OR Apache-2.0 |
| url | 2.5.9 | MIT OR Apache-2.0 |
| urlpattern | 0.6.0 | MIT |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT |
| utf_types | 1.0.0 | Apache-2.0 OR MIT |
| uuid | 1.29.3 | Apache-2.0 OR MIT |
| version_check | 0.9.5 | MIT/Apache-2.0 |
| walkdir | 2.5.1 | Unlicense/MIT |
| web-time | 1.1.0 | MIT OR Apache-2.0 |
| web_atoms | 0.3.0 | MIT OR Apache-2.0 |
| webview2-com | 0.39.1 | MIT |
| webview2-com-macros | 0.8.1 | MIT |
| webview2-com-sys | 0.39.1 | MIT |
| winapi-util | 0.1.11 | Unlicense OR MIT |
| window-vibrancy | 0.8.1 | Apache-2.0 OR MIT |
| windows | 0.54.0 | MIT OR Apache-2.0 |
| windows | 0.62.2 | MIT OR Apache-2.0 |
| windows-collections | 0.3.2 | MIT OR Apache-2.0 |
| windows-core | 0.54.0 | MIT OR Apache-2.0 |
| windows-core | 0.62.2 | MIT OR Apache-2.0 |
| windows-future | 0.3.2 | MIT OR Apache-2.0 |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 |
| windows-link | 0.101.0 | MIT OR Apache-2.0 |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| windows-numerics | 0.3.1 | MIT OR Apache-2.0 |
| windows-result | 0.1.2 | MIT OR Apache-2.0 |
| windows-result | 0.4.1 | MIT OR Apache-2.0 |
| windows-strings | 0.5.1 | MIT OR Apache-2.0 |
| windows-sys | 0.101.0 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 |
| windows-threading | 0.2.1 | MIT OR Apache-2.0 |
| windows-version | 0.1.7 | MIT OR Apache-2.0 |
| windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 |
| winnow | 1.0.5 | MIT |
| winreg | 0.56.0 | MIT |
| writeable | 0.6.4 | Unicode-3.0 |
| wry | 0.58.2 | Apache-2.0 OR MIT |
| yoke | 0.8.4 | Unicode-3.0 |
| yoke-derive | 0.8.4 | Unicode-3.0 |
| zerofrom | 0.1.8 | Unicode-3.0 |
| zerofrom-derive | 0.1.8 | Unicode-3.0 |
| zeroize | 1.9.2 | Apache-2.0 OR MIT |
| zeroize_derive | 1.5.0 | Apache-2.0 OR MIT |
| zerotrie | 0.2.5 | Unicode-3.0 |
| zerovec | 0.11.9 | Unicode-3.0 |
| zerovec-derive | 0.11.7 | Unicode-3.0 |
| zip | 9.9.0 | MIT |
| zlib-rs | 0.6.9 | Zlib |
| zmij | 1.0.23 | MIT |
| zopfli | 0.8.4 | Apache-2.0 |

## Bibliotecas Rust só do Linux

A versão para Linux usa boa parte da lista acima e mais estes 89 pacotes.

| Pacote | Versão | Licença |
|---|---|---|
| alsa | 0.9.1 | Apache-2.0/MIT |
| alsa-sys | 0.3.1 | MIT |
| async-broadcast | 0.7.2 | MIT OR Apache-2.0 |
| async-channel | 2.5.0 | Apache-2.0 OR MIT |
| async-executor | 1.14.1 | Apache-2.0 OR MIT |
| async-io | 2.6.0 | Apache-2.0 OR MIT |
| async-lock | 3.5.0 | Apache-2.0 OR MIT |
| async-process | 2.6.0 | Apache-2.0 OR MIT |
| async-recursion | 1.2.0 | MIT OR Apache-2.0 |
| async-signal | 0.2.15 | Apache-2.0 OR MIT |
| async-task | 4.8.0 | Apache-2.0 OR MIT |
| async-trait | 0.1.92 | MIT OR Apache-2.0 |
| atk | 0.19.0 | MIT |
| atk-sys | 0.19.0 | MIT |
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT |
| blocking | 1.7.0 | Apache-2.0 OR MIT |
| cairo-rs | 0.22.11 | MIT |
| cairo-sys-rs | 0.22.9 | MIT |
| concurrent-queue | 2.5.0 | Apache-2.0 OR MIT |
| dbus | 0.9.12 | Apache-2.0/MIT |
| dlopen2 | 0.8.2 | MIT |
| dlopen2_derive | 0.4.3 | MIT |
| endi | 1.1.1 | MIT |
| enumflags2 | 0.7.12 | MIT OR Apache-2.0 |
| enumflags2_derive | 0.7.12 | MIT OR Apache-2.0 |
| errno | 0.3.15 | MIT OR Apache-2.0 |
| event-listener | 5.4.2 | Apache-2.0 OR MIT |
| event-listener-strategy | 0.5.4 | Apache-2.0 OR MIT |
| field-offset | 0.3.6 | MIT OR Apache-2.0 |
| futures-channel | 0.3.34 | MIT OR Apache-2.0 |
| futures-core | 0.3.34 | MIT OR Apache-2.0 |
| futures-executor | 0.3.34 | MIT OR Apache-2.0 |
| futures-io | 0.3.34 | MIT OR Apache-2.0 |
| futures-lite | 2.7.0 | Apache-2.0 OR MIT |
| futures-macro | 0.3.34 | MIT OR Apache-2.0 |
| futures-task | 0.3.34 | MIT OR Apache-2.0 |
| futures-util | 0.3.34 | MIT OR Apache-2.0 |
| gdk | 0.19.0 | MIT |
| gdk-pixbuf | 0.22.11 | MIT |
| gdk-pixbuf-sys | 0.22.9 | MIT |
| gdk-sys | 0.19.0 | MIT |
| gdkwayland-sys | 0.19.0 | MIT |
| gdkx11 | 0.19.0 | MIT |
| gdkx11-sys | 0.19.0 | MIT |
| gio | 0.22.11 | MIT |
| gio-sys | 0.22.11 | MIT |
| glib | 0.22.11 | MIT |
| glib-macros | 0.22.11 | MIT |
| glib-sys | 0.22.11 | MIT |
| gobject-sys | 0.22.9 | MIT |
| gtk | 0.19.0 | MIT |
| gtk-sys | 0.19.0 | MIT |
| gtk3-macros | 0.19.0 | MIT |
| hex | 0.4.3 | MIT OR Apache-2.0 |
| is-docker | 0.2.0 | MIT |
| is-wsl | 0.4.0 | MIT |
| javascriptcore-rs | 2.1.0 | MIT |
| javascriptcore-rs-sys | 2.1.0 | MIT |
| jiff | 1.1.1 | Unlicense OR MIT |
| jiff-core | 1.1.1 | Unlicense OR MIT |
| libdbus-sys | 0.2.7 | Apache-2.0/MIT |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| memoffset | 0.9.1 | MIT |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| ordered-stream | 0.2.0 | MIT OR Apache-2.0 |
| pango | 0.22.9 | MIT |
| pango-sys | 0.22.11 | MIT |
| parking | 2.2.1 | Apache-2.0 OR MIT |
| piper | 0.2.5 | MIT OR Apache-2.0 |
| polling | 3.12.0 | Apache-2.0 OR MIT |
| proc-macro-crate | 3.5.0 | MIT OR Apache-2.0 |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| signal-hook-registry | 1.4.9 | MIT OR Apache-2.0 |
| slab | 0.4.12 | MIT |
| soup3 | 0.9.0 | MIT |
| soup3-sys | 0.9.0 | MIT |
| toml_edit | 0.25.21+spec-1.1.0 | MIT OR Apache-2.0 |
| urlencoding | 2.1.3 | MIT |
| webkit2gtk | 3.1.0 | MIT |
| webkit2gtk-sys | 3.1.0 | MIT |
| x11 | 2.21.0 | MIT |
| x11-dl | 2.21.0 | MIT |
| zbus | 5.19.0 | MIT |
| zbus_macros | 5.19.0 | MIT |
| zbus_names | 4.3.5 | MIT |
| zcheapstr | 1.4.0 | MIT |
| zvariant | 5.15.1 | MIT |
| zvariant_derive | 5.15.1 | MIT |
| zvariant_utils | 4.2.0 | MIT |
