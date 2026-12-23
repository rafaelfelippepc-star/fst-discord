# FST — aplicativo de PC (Tauri)

Janela própria para o FST, igual ao Discord instalado: carrega a interface
do servidor (local ou link HTTPS) numa janela do app, com **atalhos globais
de teclado e botão do mouse** que funcionam **com o jogo em foco** —
apertar para falar (segurar), mutar e ensurdecer —, **bandeja do sistema**,
**iniciar com o Windows já minimizado na bandeja** e **atualização
automática** pelo GitHub Releases (adiável enquanto estiver em voz).

> O app é distribuído pronto (instalador + atualização automática pelo
> GitHub). As instruções de compilar abaixo são só para desenvolvimento.
> O servidor FST e o modo link **não** dependem do app — ele é um conforto
> extra, principalmente pelo PTT global.

## Como usar

1. Abra o app. Na primeira vez (sem servidor salvo) ele **procura o
   link atual publicado** e conecta sozinho quando o servidor ligar —
   pode deixar aberto procurando. Enquanto procura/conecta, aparece
   uma tela própria de carregando (logo FST + estado da procura) —
   não a de configuração. A configuração só aparece se a busca
   falhar de verdade (sem servidor depois de algumas tentativas;
   a procura continua atrás dela) ou clicando em **Configurações**
   na tela de carregando (dá para voltar para a tela de procura).
2. **Endereço do servidor** (se quiser fixar um): `http://localhost:3000`
   se o servidor roda no seu PC, ou o link `https://…trycloudflare.com`
   de quem hospeda (modo link). Clique em **Salvar e conectar**. O endereço fica salvo e
   nas próximas aberturas o app já entra direto. Se o endereço salvo for
   um link de túnel (que muda a cada ligação), o app **detecta o link
   atual sozinho** e conecta quando o servidor ligar — pode deixar aberto
   procurando (nova tentativa a cada 20s, espaçando depois de ~5 min).
   - **Limite honesto da prova de identidade**: antes de conectar, o
     app exige o `/api/health` exato (quando legível) **e** os cinco
     ícones do FST com as dimensões exatas. Isso barra serviço
     qualquer e cópia parcial, mas health/ícones são públicos e
     copiáveis — não é prova criptográfica de que o outro lado é o
     servidor de vocês. Por isso o app só promove um link a servidor
     salvo **sozinho** quando ele veio **publicado como atual** no
     repositório; um link salvo de ligação anterior que responde sem
     estar publicado como atual pede o clique em **Salvar e
     conectar** (confirmação explícita) em vez de conectar em
     silêncio — é o caso de um subdomínio de túnel morto reusado por
     terceiro. Se mesmo assim uma página falsa copiar tudo e estiver
     publicada como atual, digitar a senha nela continua sendo risco:
     confira o endereço quando algo parecer fora do normal.
3. **Atalhos globais — configuração única**: normalmente você **não**
   configura atalho no app. As teclas/botão escolhidos nas
   **configurações de voz dentro do FST** são sincronizados para o app e
   passam a valer globalmente, com o jogo em foco. Não há tecla separada
   do app nem padrões escondidos: sem nada escolhido no FST, nenhum
   atalho global está registrado. A janelinha de configuração do app
   **mostra** o que está valendo e serve de ajuste manual (clique no
   campo e aperte a tecla/botão; Esc cancela e Backspace/Delete apaga
   mutar/ensurdecer/mouse (o apertar-para-falar de teclado precisa de
   uma tecla; com Ctrl/Alt/Shift junto, Esc/Backspace/Delete viram
   atalho); **Salvar** para valer). Salvar na janelinha só altera os campos que você mexeu
   nela — nunca reverte atalhos/presença de jogo sincronizados pela
   página. Se a tecla já estiver usada por outro programa, o app avisa
   quais falharam e mantém os demais.
   - **PTT de mouse global funciona**: botão lateral **Mouse 4/5**, do
     meio **Mouse 3** ou direito **Mouse 2**, segurar para falar, com o
     jogo em foco e **sem bloquear o clique** no jogo. Exceção: com
     **Mouse 2** e **em voz**, fora das janelas do FST o clique
     direito é só o PTT (não abre o menu do jogo ao soltar); fora
     de voz, ou dentro do FST, é clique direito normal. Mutar/ensurdecer
     globais são de teclado. Para o PTT funcionar, ative o modo
     **apertar para falar** nas configurações de voz dentro do FST; o
     atraso ao soltar configurado lá vale para o atalho global também.
   - Trocar a tecla/botão do PTT, sair da voz, fechar/sair do app ou o
     hook do mouse morrer **solta o PTT preventivamente** — o microfone
     nunca fica preso aberto por um "soltou" perdido. Se o hook do mouse
     cair, o app o reinstala sozinho com espera crescente.
4. **Bandeja**: fechar a janela esconde o app na bandeja (perto do
   relógio), sem encerrar — a voz continua. Clique no ícone para abrir;
   botão direito tem **Abrir FST**, **Configurações**, **Mutar**,
   **Ensurdecer**, **Verificar atualização**, **Cancelar download da
   atualização** (só habilitado durante um download) e **Sair** (sair de verdade
   é por ali). Menção com a janela escondida/sem foco gera notificação do
   sistema, marca o tooltip da bandeja e pisca na barra de tarefas até
   você voltar. Dá para desligar o "fechar esconde na bandeja" na tela de
   configuração. Abrir o app de novo com ele já aberto só traz a janela
   existente para a frente (instância única).
5. **Iniciar com o Windows**: opção na tela de configuração, com o
   complemento **já minimizado na bandeja** (ligado por padrão): ao ligar
   o PC o app sobe escondido, conecta sozinho por trás e nenhuma janela
   pipoca — clique no ícone da bandeja quando quiser abrir. Desligando o
   complemento, ele inicia com a janela aberta.
6. **Atualização automática**: o app verifica ao abrir e a cada 30 min
   (e no botão **Verificar atualização** da bandeja/configurações). O
   aviso traz o número **e as notas reais da versão** (seção da versão
   no `NOVIDADES.md` da raiz, a mesma que vai no `latest.json`), e
   o botão padrão é o **Depois** — Enter nunca aceita sem querer. O
   download só começa depois de aceitar: avisa por notificação, o
   progresso fica no tooltip do ícone da bandeja e dá para **cancelar
   pelo menu da bandeja**. Se houver alterações não salvas nas
   Configurações, ele pergunta antes de instalar (descartar ou voltar
   e salvar) — nada é descartado em silêncio. Avisos informativos não
   empilham: um por vez, e o que ninguém responde fecha no prazo. Com a opção **adiar atualização enquanto estiver em voz**
   ligada (padrão), a verificação automática **não mostra o aviso nem
   instala no meio da call**: o aviso aparece ao **sair da voz**. Com a
   janela escondida/minimizada ou o jogo na frente, o aviso automático
   espera você **abrir a janela** — isso vale mesmo com o adiamento em
   voz desligado (desligar só faz instalar mesmo em voz; nunca pipoca
   da bandeja por cima do jogo). Se você aceitar e estiver em voz ao
   terminar de baixar, a **instalação** espera você sair da voz (baixar
   não corta a call; instalar, no Windows, fecha o app); desligar o
   adiamento ou trocar/apagar o endereço do servidor faz a pendente
   reagir na hora, sem esperar sair da voz. Se fechar o app antes de
   sair da voz, a próxima abertura baixa de novo. Clicar **Depois**
   adia aquela versão por algumas horas (a bandeja mostra a versão
   esperando no tooltip; versão mais nova avisa normalmente).
   Verificação manual sempre mostra na hora, mesmo em voz. A versão
   instalada aparece na tela de procura e nas configurações do app.

## Onde ficam configuração e log

Na pasta de configuração do app — no Windows,
`%APPDATA%\com.fst.discordcaseiro\`:

- `config.json` — endereço do servidor, atalhos, autostart, bandeja,
  adiamento de atualização, presença de jogo. A escrita é **atômica**
  (arquivo temporário + renomear): queda de energia no meio de um salvar
  nunca deixa o arquivo pela metade. Se um `config.json` ilegível for
  encontrado na abertura, ele é guardado como
  `config.json.corrompido-<data>` e o app parte do padrão.
- `fst-desktop.log` — diagnóstico (registro/disparo de atalho global,
  hook do mouse, atualização, autostart). Passando de 1 MB, gira para
  `fst-desktop.log.1` (só um antigo é mantido).

## Como os atalhos globais chegam na página

O app escuta as teclas no sistema inteiro (plugin oficial
`tauri-plugin-global-shortcut`) e o botão do mouse por um hook próprio do
Windows (`WH_MOUSE_LL`, cujo callback só enfileira o evento para uma
thread processar — sem I/O no callback, para o Windows não remover o hook
por lentidão). Ele injeta eventos na página do FST:

```js
window.dispatchEvent(new CustomEvent('fst-global-ptt', { detail: { pressed: true } }))
window.dispatchEvent(new CustomEvent('fst-global-mute'))
window.dispatchEvent(new CustomEvent('fst-global-deafen'))
window.dispatchEvent(new CustomEvent('fst-game-presence', { detail: { game: 'Rust' } }))
```

O cliente web (`web/app.js`) escuta esses eventos e age igual ao atalho
local: PTT abre/fecha com o atraso configurado, mutar/ensurdecer alternam.

No sentido contrário, a página pode chamar estes comandos do app (só
estes; nenhuma permissão extra é exposta à página remota):

```js
invoke("set_global_shortcuts", { ptt, mute, deafen }) // atalhos das config. de voz
invoke("set_game_presence", { enabled, extra })       // presença de jogo
invoke("set_voice_state", { inVoice: true })          // entrou em voz (adia atualização)
invoke("set_voice_state", { inVoice: false })         // saiu da voz
invoke("avisar_bandeja", { titulo, texto })           // menção -> notificação/bandeja
invoke("verificar_atualizacao_agora")                 // botão do Sobre
```

## Instalador: assinatura, WebView2 e arquitetura

- **Sem assinatura Authenticode** (45): certificado de assinatura de
  código do Windows é pago e o projeto não tem um. Na primeira
  instalação o SmartScreen pode mostrar "O Windows protegeu o
  computador" — clique em **Mais informações → Executar assim mesmo**
  **só** se o instalador veio da release oficial do repositório do
  dono. A assinatura que protege as **atualizações** é outra
  (minisign do updater, conferida pelo app antes de instalar); ela
  não cobre a primeira instalação baixada na mão.
- **WebView2**: o instalador embute o bootstrapper oficial
  (`embedBootstrapper`, silencioso) e exige runtime **120 ou mais
  novo** (`minimumWebview2Version`). Se o PC já tem runtime nessa
  faixa (Windows 10/11 atualizado tem, bem acima), nada baixa. Se
  não tiver — ou tiver um runtime velho demais —, o bootstrapper
  baixa/atualiza o runtime da Microsoft durante a instalação; nesse
  caso precisa de internet para instalar. As instruções de
  instalação manual (SmartScreen, WebView2 e downgrade) vão também
  nas **notas de cada release** do GitHub, no lugar do download —
  não só neste README.
- **Só Windows x86_64** (Intel/AMD 64 bits): não há build ARM64.
  Em Windows ARM, a emulação x64 pode até abrir o app, mas não é
  suportado nem testado (hook de mouse/atalhos globais podem falhar).
- Instalação **por usuário** (sem pedir admin), em português.
  **Recuperação**: se uma versão nova quebrar, instale o setup
  oficial da versão anterior **por cima** (sem desinstalar antes; a
  configuração fica) — o instalador aceita esse downgrade manual.
  Quem nunca rebaixa é a **atualização automática**: ela só instala
  versão maior, com assinatura amarrada à versão
  (`requireSignedVersion`); nenhum manifesto faz o app voltar
  sozinho para uma versão antiga.
- **Smoke no CI**: cada instalador compilado (bundle de teste e o da
  release, antes de assinar/promover) é instalado e aberto no runner
  Windows — janela visível com título/retângulo/conteúdo renderizado
  conferidos (não só processo vivo), config vazia, `localhost` (com
  rotação do log forçada), túnel e config completa semeada
  (geometria/atalhos/autostart/`[::1]:3000` com prova de leitura),
  tudo hermético (proxy morto até o app fechar, inclusive com ele
  mantido aberto; resposta de rede apesar do proxy morto falha o
  smoke), tela local provada no log (janela principal e
  Configurações abertas de verdade, com a versão), metadados do
  executável conferidos, upgrade
  simulado, downgrade manual (tentativa interativa clicando nos
  botões; se a UI não completar no runner, o caminho silencioso é
  provado e o limite fica registrado no log), instalação com o app
  aberto, `--minimized` × `--atualizado` e desinstalação sem resíduo
  nem autostart órfão, conferindo a config preservada. Retomada de
  release já completa roda o smoke no instalador baixado antes de
  promover (sem prova, não promove). E o **updater ponta a ponta**
  roda no CI com chave sintética descartável e endpoint local:
  compila a versão atual e uma fictícia maior do mesmo código, assina
  a maior, serve `latest.json` + instalador localmente, instala a
  atual, clica **Atualizar agora** no diálogo de verdade e prova
  download assinado (`requireSignedVersion`), instalação e
  relançamento `--atualizado` — sem tocar no segredo real, que só
  entra no passo de assinar. Mudar o
  script do smoke dispara bundle+smoke no CI. Falha do smoke sobe
  resumo/log/config como artefato do job. Compilar verde não basta:
  tem que abrir. Limites do smoke, sem fingimento: não há instalador
  antigo no job (baixar um quebraria o hermético), então
  upgrade/downgrade provam a **decisão** do instalador diante da
  versão registrada, não um binário antigo de verdade; e o caminho
  do bootstrapper do WebView2 (baixar o runtime) não é exercitado —
  exigiria remover o runtime do runner. O smoke registra a versão
  do runtime presente (≥ mínimo) antes/depois e prova que a
  instalação com ele presente não o altera.

## Limites honestos

- **PTT de mouse é só no Windows** (hook `WH_MOUSE_LL`); fora dele, só
  teclado global. Se o Windows remover o hook em silêncio com a thread
  viva, não há API para detectar — a defesa é o callback instantâneo
  (nada para estourar o teto do Windows), a reinstalação quando a thread
  do hook encerra e um vigia que solta o PTT se o botão ficar "apertado"
  por mais de 10 minutos (soltou perdido não deixa o mic aberto).
- **Adiar atualização em voz depende de a página avisar**
  (`set_voice_state`). Se a página não avisar, o app não sabe que você
  está em call: vale então o adiamento com a janela escondida/minimizada
  ou o jogo na frente, e o **Depois** por algumas horas. E se a página
  avisar "em voz" e nunca avisar a saída (ex.: fechou sem avisar), o
  estado preso expira sozinho (vigia com prazo) e a pendente volta a
  ser oferecida — o log registra o motivo de cada adiamento, e o
  tooltip da bandeja mostra a versão esperando.
- O app **não é o servidor**: ele só abre a interface. Alguém precisa estar
  com o servidor ligado (`INICIAR.bat` ou `INICIAR-COM-LINK.bat`).
- **Endereço sem esquema** (`192.168.0.10:3000`, `meu-pc`, domínio):
  rede local/privada/CGNAT/Tailscale (`100.64–127.x`, `*.ts.net`,
  `*.local`, IPv6 local) vira `http://` — esses endereços não têm
  certificado. Nome ou IP **público** pelado vira `https://` (senha
  nunca vai em HTTP puro por esquecimento); se o seu servidor público
  só serve HTTP, digite `http://` explicitamente.
- Microfone/câmera/tela dentro do app seguem a mesma regra do navegador:
  `localhost` ou HTTPS. Com o link HTTPS ou servidor local, funciona;
  pelo IP da rede local (`http://192.168…`), pode bloquear.
- A barrinha flutuante "…está compartilhando uma janela. Parar
  compartilhamento / Ocultar" ao transmitir tela é do **WebView2**
  (Chromium), igual à do Chrome: o app **não tem API suportada para
  suprimi-la** — no Windows o `getDisplayMedia` não passa pelo handler
  de permissão do Tauri/wry (o WebView2 não expõe kind de captura de
  tela; conferido no wry 0.58.2 fixado), e esconder a janela dela na
  mão (HWND) já derrubou outro app Tauri durante a captura, então não
  fazemos isso. Clique em **Ocultar** para recolher; para parar, use o
  botão **Parar** no quadro ou o botão de tela (**Parar transmissão**)
  dentro do FST — parar pela barrinha também sincroniza.
- Atalho global pode conflitar com o jogo/outro programa se a mesma tecla
  já estiver registrada — troque a tecla nas configurações de voz do FST.
- Presença de jogo ("jogando X") é opcional, desligada por padrão, e
  detecta pelo nome do processo dos jogos da turma + extras configurados.

## Compilar (desenvolvimento, Windows)

Pré-requisitos, uma única vez: **Rust** (<https://rustup.rs>),
**ferramentas de build MSVC** ("Desktop development with C++" do Visual
Studio Build Tools), **WebView2** (já vem no Windows 10/11 atualizado) e
**Node.js 20 ou mais novo** (`.nvmrc`/`engines`; o CI usa 24,
mas publicar/compilar local não exige a versão exata; só para a
ferramenta de build do Tauri).

Na pasta `desktop/`:

```powershell
npm ci --ignore-scripts
npm run build -- --no-sign --bundles nsis -- --locked
```

`--no-sign`: build local não assina o updater (quem assina é o
GitHub, com a chave nos secrets). Compilar com a chave/endereço do
updater ainda em placeholder gera instalador que **nunca recebe
atualização automática** — o `COMPILAR-APP.bat` avisa e pede
confirmação nesse caso; rode o `PREPARAR-GITHUB.bat` antes de
distribuir. Ele também avisa se a **mesma versão já está instalada**
neste PC: instalar por cima não faz o app receber essa versão pela
atualização automática de novo (ela só instala versão maior).

Isso gera **um instalador só** (NSIS) em
`desktop\src-tauri\target\release\bundle\nsis\` (`.exe`). Não há mais
`.msi`: quem instalou uma versão antiga em MSI deve desinstalar o MSI
uma vez (Configurações > Aplicativos) e instalar o NSIS, para não
ficar com duas instalações. Toolchain: Rust pinado em
`rust-toolchain.toml`; Node 20+ (`.nvmrc` na raiz); dependências sempre
com `npm ci` (exatamente o `package-lock.json`). Para só testar sem
instalar: `npm run dev`.

Domínio próprio, servidor na rede local ou porta diferente do padrão
funcionam: ao conectar/salvar, o app registra a origem exata do
servidor salvo e só essa origem pode usar os comandos do app
(atalhos, presença, bandeja). Endereço que não responde não é salvo.
Download de executável/script é bloqueado com aviso.
Alternativa sem Node: `cargo install tauri-cli --version "=2.13.1" --locked`
(mesma versão pinada do `package.json`) e depois `cargo tauri build`
(ou `dev`), de dentro de `desktop\`.

## Estrutura

```
desktop/
  package.json            scripts (npm run dev / npm run build), CLI do Tauri v2
  src/                    tela de configuração (HTML/CSS/JS puro, sem bundler)
    index.html  style.css  main.js
  src-tauri/
    Cargo.toml            tauri 2 + plugins oficiais 2 (+ windows-sys p/ o hook)
    tauri.conf.json       sem janela declarada (nasce em código), bundle, updater
    build.rs              comandos expostos à página (permissões allow-*)
    capabilities/         permissões da tela local e da página remota do FST
    icons/                gerados da logo FST (web/logo.png)
    src/main.rs           config (mesclagem + escrita atômica), atalhos globais,
                          hook do mouse, bandeja, autostart minimizado,
                          atualização adiada em voz, presença de jogo
```

Para regenerar os ícones a partir da logo (opcional):
`npm run tauri icon ..\web\logo.png` (de dentro de `desktop\`).


## Segurança e diagnóstico (pós-2.29.0)

- O shim `window.__TAURI__` (comandos mínimos da página) só
  existe no **frame principal** e só na origem do servidor
  salvo: iframe embutido pela página não recebe `invoke`, e o
  Rust confere a URL da janela em todo comando (capability
  `remote-fst.json`).
- A janela de **configurações recusa qualquer download**; na
  janela principal, download `data:` só vale vindo da tela
  local ou da origem salva, e extensões perigosas são
  barradas.
- Se o app travar com panic, o registro vai p/
  `fst-desktop.log` na pasta de configuração do app
  (`%APPDATA%\com.fst.discordcaseiro` no Windows).
- Se o Explorer reiniciar e o ícone da bandeja sumir, o app
  readiciona o ícone sozinho.
