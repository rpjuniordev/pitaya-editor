# Gera as vozes guia do Pitaya com a voz Microsoft Maria (pt-BR).
# Uso:  pwsh -ExecutionPolicy Bypass -File gerar_vozes.ps1
# Cada arquivo e um WAV de 44100 Hz, mono, 16 bits. O nome do arquivo tem de
# bater com o nome da parte no Pitaya (ex.: refrao.wav fala quando a parte se chama "Refrão").
param(
    [string]$Saida = "C:\Pitaya\vozes",
    [string]$Voz = "Microsoft Maria Desktop",
    [int]$Velocidade = 0    # de -10 (lento) a 10 (rapido)
)

Add-Type -AssemblyName System.Speech
$sintetizador = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
    $sintetizador.SelectVoice($Voz)
} catch {
    Write-Host "Voz '$Voz' nao encontrada. Vozes instaladas:"
    $sintetizador.GetInstalledVoices() | ForEach-Object { "  " + $_.VoiceInfo.Name + " (" + $_.VoiceInfo.Culture + ")" }
    exit 1
}
$sintetizador.Rate = $Velocidade
$sintetizador.Volume = 100

$formato = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo -ArgumentList 44100, ([System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen), ([System.Speech.AudioFormat.AudioChannel]::Mono)
New-Item -ItemType Directory -Force -Path $Saida | Out-Null

$frases = [ordered]@{
    "intro"        = "Intro"
    "verso"        = "Verso"
    "pre-refrao"   = "Pré refrão"
    "refrao"       = "Refrão"
    "ponte"        = "Ponte"
    "instrumental" = "Instrumental"
    "solo"         = "Solo"
    "final"        = "Final"
}

foreach ($chave in $frases.Keys) {
    $arquivo = Join-Path $Saida "$chave.wav"
    $sintetizador.SetOutputToWaveFile($arquivo, $formato)
    $sintetizador.Speak($frases[$chave])
    $sintetizador.SetOutputToNull()
    Write-Host "ok  $arquivo"
}
$sintetizador.Dispose()
Write-Host "Pronto! Vozes geradas em $Saida"
