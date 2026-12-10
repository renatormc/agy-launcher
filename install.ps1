# Instala o Antigravity Launcher para o usuario atual (nao precisa de administrador).
# Este arquivo usa apenas ASCII: o PowerShell 5.1 pode trocar acentos em "irm | iex".
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $base = 'https://github.com/renatormc/agy-launcher/releases/latest/download'
    if ($env:AGY_LAUNCHER_URL) { $base = $env:AGY_LAUNCHER_URL }
    $file = 'agy-launcher-windows-x86_64.exe'
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\agy-launcher'
    $exe = Join-Path $dir 'agy-launcher.exe'
    $new = "$exe.new"
    $old = "$exe.old"

    New-Item -ItemType Directory -Force -Path $dir | Out-Null

    Write-Host 'Baixando o Antigravity Launcher...'
    Invoke-WebRequest -UseBasicParsing "$base/$file" -OutFile $new
    $sum = "$new.sha256"
    Invoke-WebRequest -UseBasicParsing "$base/$file.sha256" -OutFile $sum
    $expected = ((Get-Content $sum -Raw).Trim() -split '\s+')[0]
    Remove-Item $sum
    if ((Get-FileHash $new -Algorithm SHA256).Hash -ne $expected) {
        Remove-Item $new
        throw 'O arquivo baixado esta corrompido. Tente novamente.'
    }

    # Um programa aberto nao pode ser substituido, mas pode ser renomeado.
    Remove-Item $old -Force -ErrorAction SilentlyContinue
    if (Test-Path $exe) {
        if (Test-Path $old) { throw 'Feche as janelas do Antigravity Launcher e tente novamente.' }
        Move-Item $exe $old
    }
    Move-Item $new $exe
    Remove-Item $old -Force -ErrorAction SilentlyContinue

    $process = Start-Process $exe -ArgumentList '--install' -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw 'Nao foi possivel criar os atalhos.' }

    Write-Host 'Pronto! Use o icone "Antigravity Launcher" na area de trabalho,'
    Write-Host 'ou clique com o botao direito em uma pasta e escolha "Abrir com Antigravity".'
}
