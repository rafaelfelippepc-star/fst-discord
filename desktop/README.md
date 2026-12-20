# FST — aplicativo de PC (Tauri)

Janela própria para o FST, igual ao Discord instalado: carrega a interface
do servidor (local ou link HTTPS) numa janela do app, com **atalhos globais
de teclado** que funcionam **com o jogo em foco** — apertar para falar
(segurar), mutar e ensurdecer —, **bandeja do sistema** e opção de
**iniciar com o Windows**.

> ⚠️ **Este app ainda precisa ser compilado no seu PC** (ele não vem pronto
> no zip). É um passo único, abaixo. O servidor FST e o modo link **não**
> dependem dele — o app é um conforto extra, principalmente pelo PTT global.

## Pré-requisitos (Windows, uma única vez)

1. **Rust** — você já tem (é o mesmo do servidor): <https://rustup.rs>
2. **Ferramentas de build MSVC** — "Desktop development with C++" do
   Visual Studio Build Tools: <https://visualstudio.microsoft.com/pt-br/visual-cpp-build-tools/>
   (o instalador do Rust costuma avisar se faltar)
3. **WebView2** — já vem no Windows 10/11 atualizado. Se faltar:
   <https://developer.microsoft.com/pt-br/microsoft-edge/webview2/>
4. **Node.js** (só para a ferramenta de build do Tauri):
   <https://nodejs.org> — versão LTS

## Compilar e gerar o instalador

Na pasta `desktop/`:

```powershell
npm install
npm run build
```

Isso gera o instalador em
`desktop\src-tauri\target\release\bundle\nsis\` (`.exe` NSIS) e
`...\bundle\msi\` (`.msi`). Instale um deles e pronto — o app **FST**
aparece no menu Iniciar.

Para só testar sem instalar (modo desenvolvimento):

```powershell
npm install
npm run dev
```

Alternativa sem Node, usando o CLI via cargo:

```powershell
cargo install tauri-cli --version "^2"
cargo tauri build    # ou: cargo tauri dev
```

(rodando de dentro de `desktop\`).

## Como usar

1. Abra o app. Na primeira vez aparece a **tela de configuração**.
2. **Endereço do servidor**: `http://localhost:3000` se o servidor roda no
   seu PC, ou o link `https://…trycloudflare.com` de quem hospeda
   (modo link). Clique em **Salvar e conectar**. O endereço fica salvo
   (arquivo `config.json` na pasta de configuração do app) e nas próximas
   aberturas o app já entra direto.
3. **Atalhos globais**: clique no botão do atalho e aperte a tecla
   (padrões: PTT **F9**, mutar **Ctrl+Shift+M**, ensurdecer
   **Ctrl+Shift+D**). Esc cancela, Backspace apaga. Clique em **Salvar**
   para valer. Se a tecla já estiver usada por outro programa, o app avisa
   e mantém os atalhos antigos.
   - Para o PTT funcionar, ative o modo **apertar para falar** nas
     configurações de voz **dentro do FST**. O atraso ao soltar que você
     configurou lá vale para o atalho global também.
4. **Bandeja**: fechar a janela esconde o app na bandeja (perto do relógio),
   sem encerrar — a voz continua. Clique no ícone para abrir; botão direito
   tem **Configurações**, **Mutar**, **Ensurdecer** e **Sair** (sair de
   verdade é por ali). Dá para desligar esse comportamento e ligar
   **Iniciar com o Windows** na tela de configuração.

## Como os atalhos globais chegam na página

O app escuta as teclas no sistema inteiro (plugin oficial
`tauri-plugin-global-shortcut`) e injeta eventos na página do FST:

```js
window.dispatchEvent(new CustomEvent('fst-global-ptt', { detail: { pressed: true } }))
window.dispatchEvent(new CustomEvent('fst-global-mute'))
window.dispatchEvent(new CustomEvent('fst-global-deafen'))
```

O cliente web (`web/app.js`) escuta esses eventos e age igual ao atalho
local: PTT abre/fecha com o atraso configurado, mutar/ensurdecer alternam.
Funciona igual se a página estiver no navegador e algum outro programa
injetar os mesmos eventos.

## Limites honestos

- **Botão do mouse global NÃO é suportado**: o plugin oficial de atalho
  global do Tauri só aceita teclado. PTT/mutar de mouse continuam existindo
  dentro da página, com a janela do FST em foco (como hoje no navegador).
- **Não foi compilado/testado no Windows** por quem montou este pacote
  (ambiente Linux sem WebView2/MSVC). O código segue a API do **Tauri v2**
  com os plugins oficiais v2 (`global-shortcut`, `autostart`) — mesma
  geração, compatíveis entre si —, mas a primeira compilação é no seu PC.
  Se der erro de compilação, copie a mensagem inteira e mande para
  corrigirmos.
- O app **não é o servidor**: ele só abre a interface. Alguém precisa estar
  com o servidor ligado (`INICIAR.bat` ou `INICIAR-COM-LINK.bat`).
- Microfone/câmera/tela dentro do app seguem a mesma regra do navegador:
  `localhost` ou HTTPS. Com o link HTTPS ou servidor local, funciona;
  pelo IP da rede local (`http://192.168…`), pode bloquear.
- Atalho global pode conflitar com o jogo/outro programa se a mesma tecla
  já estiver registrada — troque a tecla na configuração.

## Estrutura

```
desktop/
  package.json            scripts (npm run dev / npm run build), CLI do Tauri v2
  src/                    tela de configuração (HTML/CSS/JS puro, sem bundler)
    index.html  style.css  main.js
  src-tauri/
    Cargo.toml            tauri 2 + plugins oficiais 2
    tauri.conf.json       janela, bundle NSIS/MSI, ícones
    capabilities/         permissões (só core:default; o resto roda no Rust)
    icons/                gerados da logo FST (web/logo.png)
    src/main.rs           config, atalhos globais, bandeja, autostart
```

Para regenerar os ícones a partir da logo (opcional):
`npm run tauri icon ..\web\logo.png` (de dentro de `desktop\`).
