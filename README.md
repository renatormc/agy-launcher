# Antigravity Launcher

Abre o [Antigravity CLI](https://antigravity.google/docs/cli/install) (`agy`) em uma janela própria,
para quem não usa terminal: clique no ícone, escolha a pasta e converse.

## Instalar

Você precisa já ter o Antigravity CLI instalado. Se não tiver, o programa avisa e abre a página oficial.

**Windows** (10 versão 1809 ou mais novo)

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

**Linux** (x86_64) – abra o terminal, cole e aperte Enter:

```bash
curl -fsSL https://github.com/renatormc/agy-launcher/releases/latest/download/install.sh | bash
```

Para atualizar, instale de novo por cima. Não precisa de administrador nem de `sudo`.

## Usar

- **Pelo ícone:** abra "Antigravity Launcher" e escolha a pasta.
- **Pela pasta:** clique com o botão direito nela e escolha "Abrir com Antigravity".
  - No Windows 11, o item fica em "Mostrar mais opções".
  - No GNOME, fica em "Scripts".
  - Funciona também no Dolphin (KDE) e no Nemo (Linux Mint).

Na conversa:

| Para | Faça |
| --- | --- |
| Enviar a mensagem | Enter |
| Quebrar a linha | Shift+Enter |
| Copiar | Selecione com o mouse e use Ctrl+C ou o botão direito |
| Colar | Ctrl+V ou o botão direito |
| Aumentar ou diminuir a letra | Ctrl + e Ctrl - |

## Segurança

O launcher executa `agy --dangerously-skip-permissions`: o agente **cria, altera e apaga arquivos e
executa comandos sem pedir confirmação**. O programa explica isso no primeiro uso e pede confirmação
extra na pasta pessoal inteira, na raiz de discos e em pastas do sistema. Isso é só um aviso: o agente
não fica preso à pasta escolhida.

## Desinstalar

- **Windows:** Configurações → Aplicativos → Antigravity Launcher.
- **Linux:** `~/.local/bin/agy-launcher --uninstall`

## Desenvolver

```bash
cargo run -- /caminho/da/pasta
cargo test
```

O instalador do Windows é feito com o [Inno Setup 6](https://jrsoftware.org/isinfo.php) a partir do
`installer.iss`.

Todo push na `main` compila e testa no Windows e no Linux. Para publicar uma versão, mude `version` no
`Cargo.toml`, rode `cargo check` (atualiza o `Cargo.lock`), faça o commit e envie uma tag igual:

```bash
git tag v0.2.0
git push origin main v0.2.0
```
