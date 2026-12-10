# Antigravity Launcher

Abre o [Antigravity CLI](https://antigravity.google/docs/cli/install) (`agy`) em uma janela própria,
para quem não usa terminal: clique no ícone, escolha a pasta e converse.

## Instalar

Funciona no Windows 10 (versão 1809 ou mais novo) e no Windows 11.

Se o Antigravity CLI ainda não estiver no computador, o programa avisa ao abrir e o instala para você: é só
clicar em "Instalar agora".

1. Baixe o [instalador](https://github.com/renatormc/agy-launcher/releases/latest/download/agy-launcher-setup.exe).
2. Abra o arquivo baixado e clique em "Avançar" até o fim.

Se aparecer "O Windows protegeu o computador", clique em "Mais informações" e em "Executar assim mesmo".
O aviso aparece porque o instalador ainda não tem assinatura digital.

<details>
<summary>Prefere instalar pelo PowerShell?</summary>

```powershell
irm https://github.com/renatormc/agy-launcher/releases/latest/download/install.ps1 | iex
```

</details>

<details>
<summary>Prefere instalar pelo código-fonte?</summary>

1. Instale o [Git](https://git-scm.com/download/win), o [Rust](https://rustup.rs) e o
   [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/), marcando
   "Desenvolvimento para desktop com C++" (inclui o SDK do Windows).
2. Abra um PowerShell novo e compile:

   ```powershell
   git clone https://github.com/renatormc/agy-launcher
   cd agy-launcher
   cargo build --release --locked
   ```

   O programa fica em `target\release\agy-launcher.exe` e já pode ser usado assim.
3. Para ter também os ícones e o item no botão direito das pastas, instale o
   [Inno Setup 6](https://jrsoftware.org/isdl.php), crie o instalador e abra-o:

   ```powershell
   $versao = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages[0].version
   $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
   & $iscc "/DAppVersion=$versao" installer.iss
   .\dist\agy-launcher-setup.exe
   ```

   Se o Inno Setup foi instalado só para o seu usuário, o `ISCC.exe` fica em
   `$env:LOCALAPPDATA\Programs\Inno Setup 6`.

</details>

Para atualizar, instale de novo por cima. Não precisa de administrador.

## Usar

- **Pelo ícone:** abra "Antigravity Launcher" e escolha a pasta.
- **Pela pasta:** clique com o botão direito nela e escolha "Abrir com Antigravity".
  - No Windows 11, o item fica em "Mostrar mais opções".

Na conversa:

| Para | Faça |
| --- | --- |
| Enviar a mensagem | Enter |
| Quebrar a linha | Shift+Enter |
| Copiar | Selecione com o mouse e use Ctrl+C ou o botão direito |
| Colar | Ctrl+V ou o botão direito |
| Aumentar ou diminuir a letra | Ctrl + e Ctrl - |

## Perfis

Para usar mais de uma conta do Antigravity, clique no botão no canto superior direito da tela inicial.
Ele mostra o perfil ou a conta em uso. Na conversa, o mesmo botão fica na barra de cima.

- **Salvar a conta atual:** dê um nome ao perfil e clique em "Salvar conta atual".
- **Adicionar outra conta:** dê um nome e clique em "Entrar em outra conta…". O login abre no navegador.
  Se você cancelar, a conta anterior volta.
- **Trocar de conta:** clique em "Usar". Antes, encerre as conversas abertas.
- **Remover um perfil:** apaga só o login salvo; a conta não muda.

Os perfis ficam em `%USERPROFILE%\.agy-switch` e são os mesmos do
[agy-switch](https://github.com/renatormc/agy-switcher), que faz o mesmo pelo terminal. Essa pasta também
guarda cópias dos 10 últimos logins substituídos. **Os arquivos não são criptografados:** quem tiver
acesso à sua conta do Windows pode usá-los para entrar nas suas contas. Não compartilhe essa pasta.

## Segurança

O launcher executa `agy --dangerously-skip-permissions`: o agente **cria, altera e apaga arquivos e
executa comandos sem pedir confirmação**. O programa explica isso no primeiro uso e pede confirmação
extra na pasta pessoal inteira, na raiz de discos e em pastas do sistema. Isso é só um aviso: o agente
não fica preso à pasta escolhida.

## Desinstalar

Configurações → Aplicativos → Antigravity Launcher.

Os perfis salvos não são apagados. Se não precisar deles, apague a pasta `%USERPROFILE%\.agy-switch`.

## Desenvolver

Você precisa do [Rust](https://rustup.rs) e do Visual Studio Build Tools com C++ e o SDK do Windows.

```powershell
cargo run -- C:\caminho\da\pasta
cargo test
```

O instalador do Windows é feito com o [Inno Setup 6](https://jrsoftware.org/isinfo.php) a partir do
`installer.iss`.

Todo push na `main` compila e testa no Windows. Para publicar uma versão, mude `version` no
`Cargo.toml`, rode `cargo check` (atualiza o `Cargo.lock`), faça o commit e envie uma tag igual:

```bash
git tag v0.2.0
git push origin main v0.2.0
```
