# Baixa e executa o instalador do Antigravity Launcher (nao precisa de administrador).
# Este arquivo usa apenas ASCII: o PowerShell 5.1 pode trocar acentos em "irm | iex".
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $base = 'https://github.com/renatormc/agy-launcher/releases/latest/download'
    if ($env:AGY_LAUNCHER_URL) { $base = $env:AGY_LAUNCHER_URL }
    $file = 'agy-launcher-setup.exe'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "agy-launcher-$([Guid]::NewGuid())"
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $setup = Join-Path $tmp $file
        Write-Host 'Baixando o Antigravity Launcher...'
        Invoke-WebRequest -UseBasicParsing "$base/$file" -OutFile $setup
        Invoke-WebRequest -UseBasicParsing "$base/$file.sha256" -OutFile "$setup.sha256"
        $expected = ((Get-Content "$setup.sha256" -Raw).Trim() -split '\s+')[0]
        if ((Get-FileHash $setup -Algorithm SHA256).Hash -ne $expected) {
            throw 'O arquivo baixado esta corrompido. Tente novamente.'
        }

        # Nao fecha janelas abertas: isso interromperia conversas em andamento.
        $options = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOCLOSEAPPLICATIONS'
        $process = Start-Process $setup -ArgumentList $options -Wait -PassThru
        if ($process.ExitCode -ne 0) {
            throw 'A instalacao falhou. Feche as janelas do Antigravity Launcher e tente novamente.'
        }
    } finally {
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }

    Write-Host 'Pronto! Use o icone "Antigravity Launcher" na area de trabalho,'
    Write-Host 'ou clique com o botao direito em uma pasta e escolha "Abrir com Antigravity".'
}
