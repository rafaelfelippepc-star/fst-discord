# FST — Fracos e sem talento · Discord caseiro v2

Um Discord caseiro completo, em **Rust**, para umas 10 pessoas: chat em tempo
real, canais de texto e voz, conversa de voz, câmera, transmissão de tela com
qualidade escolhida, configurações de áudio completas (inclusive apertar para
falar com atraso ao soltar) e **YouTube juntos** sincronizado para todo mundo.

O servidor é um programa só (Rust/Axum). A interface abre no navegador — seus
amigos não instalam nada, só abrem o link.

![FST](web/logo.png)

---

## Como rodar (o jeito fácil)

### Windows
1. Se ainda não tem o Rust, instale uma única vez em <https://rustup.rs>
   (baixe o `rustup-init.exe`, aperte Enter nas opções padrão).
2. Clique duas vezes em **`INICIAR.bat`**.
3. Na primeira vez ele compila (demora alguns minutos). Depois abre o
   navegador sozinho em <http://localhost:3000>.
4. **Deixe a janela preta aberta** enquanto estiver usando. Fechar a janela
   desliga o servidor para todo mundo.

### Linux / macOS
```bash
./iniciar.sh
```
(ou `cargo run --release` e abra <http://localhost:3000>)

### Como os amigos entram
- **Na mesma rede (mesmo Wi-Fi/cabo):** descubra seu IP local
  (Windows: `ipconfig` → "Endereço IPv4", algo como `192.168.0.10`) e passe
  `http://192.168.0.10:3000`. ⚠️ Veja o aviso de HTTPS abaixo: na rede local
  pelo IP, o navegador pode bloquear microfone/câmera/tela.
- **Fora de casa:** clique em **`INICIAR-COM-LINK.bat`** (Windows) ou rode
  `./iniciar-com-link.sh` (Linux/macOS) — ele sobe o servidor + um túnel
  HTTPS e mostra o **link + senha** prontos para mandar (passo a passo em
  "Amigos fora de casa" abaixo). É o jeito recomendado — funciona para todo
  mundo e libera microfone/câmera/tela.

Cada pessoa escolhe um apelido ao entrar. Pronto.

---

## O que tem

### Chat estilo Discord
- Canais de texto e de voz (botão **＋** cria canal novo para todo mundo)
- Mensagens em tempo real, salvas no servidor (`data.json`), com horário
- Reações (passe o mouse na mensagem), editar e apagar **as próprias**
  mensagens, menções `@apelido` com destaque e notificação
- **Responder mensagem** (↩️ ao passar o mouse): a resposta mostra a
  citação da original em cima; clicar na citação rola até a original e
  destaca. A citação fica salva junto da resposta, mesmo se a original
  for editada ou apagada depois
- **Fixar mensagens** (📌 ao passar o mouse; qualquer um pode fixar e
  desafixar): o botão 📌 no topo mostra as fixadas do canal, clicar rola
  até a mensagem. Ficam salvas no servidor; apagar a mensagem tira o pin
- **Buscar no canal** (campo 🔍 no topo): procura no texto e no autor,
  sem diferenciar maiúsculas nem acentos, com o trecho destacado;
  clicar num resultado rola até a mensagem
- **Enviar imagem/arquivo**: botão **📎**, **Ctrl+V** colando um print ou
  **arrastando e soltando** no chat (vários de uma vez; o texto digitado vai
  junto do primeiro). Imagens (png, jpg, gif, webp) aparecem no chat e
  ampliam com um clique; pdf, zip, txt, mp3 e mp4 viram cartão de download
  com nome e tamanho. Limite de **10 MB** por arquivo. Os arquivos ficam na
  pasta **`uploads/`** ao lado do `data.json` (nome gerado pelo servidor —
  o nome original só aparece na tela) e sobrevivem a reiniciar o servidor.
  Tipo fora da lista, arquivo disfarçado (extensão que não bate com o
  conteúdo) ou grande demais é recusado com aviso na tela. Funciona também
  na mensagem direta
- **Seletor de emoji** (😀 ao lado do campo de mensagem): grade por
  categorias (carinhas, gestos, corações, objetos, símbolos) e a seção
  **FST** no topo, com o **logo do FST** e os símbolos da casa (💀🔥👑).
  Clicar insere no texto (o logo entra como `:fst:` e aparece como imagem).
  Nas **reações** também: além dos 6 rápidos e do logo, o botão 😀＋ abre a
  grade para reagir com qualquer emoji
- **Formatação estilo Discord** (vale em canal, DM, bio e regras):
  `**negrito**`, `*itálico*` / `_itálico_`, `__sublinhado__`,
  `~~riscado~~`, `` `código` ``, bloco de código com três crases,
  `> citação` e `||spoiler||` (clique para revelar). A renderização é
  segura: o HTML de quem escreve é sempre escapado (ninguém injeta
  script pela mensagem) e código/spoiler não formatam por dentro.
  Menções e links continuam funcionando
- **Autocompletar** ao digitar: `@` sugere pessoas, `#` canais de
  texto, `:` emojis pelo nome (inclui `:fst:`) e `/` os comandos da
  casa — setas + Enter/Tab para aceitar, Esc para fechar, clique
  também funciona. Comandos: `/dado` (ou `/dado 20`), `/moeda` e
  `/flip` (resultado como **mensagem do sistema**, ninguém forja),
  `/shrug`, `/me ação` e `/ajuda`
- **Chat da sala de voz**: cada sala de voz tem conversa de texto
  própria (botão **💬 Chat da sala** no palco e 💬 na lista de canais,
  com contador de não-lidas). Só escreve quem está na sala; o
  histórico fica guardado e aparece ao entrar/abrir. Reações,
  responder e fixar funcionam igual ao canal de texto
- **Categorias e ordem dos canais** (dono): crie categorias no painel
  ou pelo botão na barra lateral, arraste canais para dentro/fora e
  reordene (no celular, botões ⬆️⬇️ e seletor de categoria no painel
  admin → Canais). Cada pessoa dobra/abre as categorias do seu jeito
  (fica salvo localmente). O **tópico do canal** é editável pelo dono
  (menu do canal ou painel) e aparece no topo. Apagar uma categoria
  não apaga os canais — eles voltam para a lista sem categoria
- Indicador "está digitando…", contador de não-lidas por canal
- Lista de membros online e de quem está em cada canal de voz
- Indicador verde de **quem está falando** (no canal, na lista e no palco)

### Perfil, status e mensagem direta
- **Foto de perfil** (Configurações → Meu perfil): escolha uma imagem e ela
  é recortada quadrada e reduzida para 256px no seu navegador antes de
  enviar (limite de 1 MB no servidor, guardada em `uploads/avatars/`).
  Aparece nos membros, na sala de voz, no palco e ao lado das suas
  mensagens — inclusive nas antigas
- **Status** 🟢 online / 🟡 ausente / 🔴 ocupado / ⚫ **invisível** (aparece
  offline para os outros, mas você continua usando tudo; se entrar numa sala
  de voz, aparece na sala como offline) e **atividade** livre de até 60
  caracteres ("jogando Rust"), mostrada na lista de membros
- **Cartão de perfil**: clique no nome/avatar de alguém para ver foto
  grande, **banner** (imagem recortada em 800×240 no navegador,
  guardada em `uploads/banners/`), **bio** de até 300 caracteres,
  cargo com cor, status/atividade e **desde quando** a pessoa está no
  servidor, com botões de DM e mencionar. Banner e bio editam em
  Configurações → Meu perfil
- Foto, status, atividade, banner e bio ficam guardados **no
  servidor, pelo apelido**
  (sem conta): quem entrar com o mesmo apelido usa o mesmo perfil
- **Mensagem direta (DM)**: clique numa pessoa (membros ou sala de voz) →
  **💬 Mensagem direta**. Conversa privada 1x1 no lugar do canal, com
  histórico salvo no servidor (últimas 500 por conversa), não-lidas com
  número vermelho, som de menção, "digitando…" e anexos. As conversas
  aparecem na barra lateral. ⚠️ Identidade é por apelido: quem entrar com o
  apelido de um dos dois vê a conversa — é privacidade de conveniência
  entre amigos, não segurança. Para proteger o seu apelido, defina um
  **código pessoal** (abaixo)
- **🔐 Código pessoal por apelido (opcional)**: em Configurações → Meu
  perfil, defina um código de 4 a 64 caracteres. A partir daí, entrar com
  o seu apelido pede o código (ele fica lembrado no seu navegador/app,
  igual à senha do servidor, e vale também para enviar foto/anexo). Quem
  só tem a senha do servidor **não** entra mais como você nem lê suas
  DMs. Apelido sem código continua entrando como sempre — ninguém é
  obrigado. O servidor guarda só um **hash com salt** (nem o dono vê o
  código); trocar/remover pede o código atual. Esqueceu? O dono remove em
  Configurações → Dono do servidor (resgate registrado no log; quem
  estiver dentro com o apelido cai e volta a entrar sem código). Errar o
  código várias vezes gera espera progressiva, igual às senhas

### Voz, câmera e tela (WebRTC)
- Entre num canal de voz clicando nele. Malha P2P (cada pessoa conecta direto
  nas outras), com negociação anti-conflito (perfect negotiation), reconexão
  automática e ICE restart quando a conexão tropeça
- Mutar / ensurdecer, câmera liga/desliga
- **Transmissão de tela com qualidade**: 480p/720p/1080p, 30 ou 60 fps,
  aplicada de verdade (limite de bitrate + resolução/fps da captura), com
  **áudio da tela** opcional. Dá para trocar a qualidade no meio da transmissão
- **Barrinha "está compartilhando uma janela"** (com **Parar
  compartilhamento** / **Ocultar**): é do Chrome (no navegador) ou do
  WebView2 (no app de PC), desenhada fora da página como aviso de
  privacidade — o FST **não consegue tirar ela da tela** (nem a página,
  nem o app: no Windows a captura de tela nem passa pelo handler de
  permissão do Tauri). Clique em **Ocultar** nela para recolher. Para
  parar pelo FST: botão **Parar** no seu próprio quadro ou o botão de
  tela dos controles, que durante a transmissão vira **Parar
  transmissão**. Parar pela barrinha também funciona e o FST sincroniza
  na hora (a transmissão encerra para todo mundo igual)
- **Palco no centro, tela toda** (como no Discord): ao entrar na voz ou
  abrir o YouTube, o palco ocupa a área principal inteira, sem rolagem da
  página, e os controles (mudo, câmera, tela, sair) ficam fixos embaixo.
  O chat de texto vira um painel lateral: botão **💬 Chat** no topo
  mostra/oculta (mensagem nova com o chat oculto aparece como número
  vermelho no botão); **👥** mostra/oculta os membros. Sem ninguém no
  palco, o chat ocupa o centro normalmente
- **Focar**: clique num quadro (tela, câmera ou pessoa) e ele fica grande
  no centro, com os demais numa faixa embaixo. **▦ Voltar à grade**, clicar
  de novo no quadro ou apertar **Esc** desfoca. Botão ⛶ = tela cheia
- **Parar de assistir / reabrir**: no quadro da transmissão de outra pessoa
  tem **✕ Parar de assistir** — o vídeo (e o áudio da tela) somem só para
  você, mas o quadro fica no palco com o botão **▶ Assistir transmissão**
  para reabrir na hora, já focado. Sair de uma "live" nunca impede voltar
- **Prévia da transmissão**: antes de clicar em Assistir, o quadro
  mostra uma **miniatura ao vivo** do que está passando (imagem de
  320px atualizada a cada ~4 segundos pelo transmissor, só quando há
  alguém na sala que ainda não assiste). Custo honesto: ~10–40 KB por
  miniatura para **cada** pessoa vendo a prévia (o servidor repassa uma
  cópia para cada uma) — bem menos que a live, e **quem só vê a prévia
  não conta como espectador** nem recebe vídeo/áudio. Quem transmite
  pode desligar em Configurações → Voz e vídeo → Tela compartilhada
  ("Mostrar prévia da minha transmissão"); desligada, o quadro volta a
  mostrar só o avatar
- **Volume individual por pessoa (0 a 200%)**: o slider no quadro de cada
  um controla quanto VOCÊ ouve aquela pessoa — voz e áudio da tela dela
  (só para você, fica salvo). Acima de 100% um amplificador (GainNode)
  aumenta o som de quem fala baixinho; em 100% é o caminho normal, sem
  distorção. Amplificar demais pode estourar o som (clipping), igual ao
  Discord
- **Selo 🔴 AO VIVO** no quadro de quem transmite a **tela** (câmera não
  tem selo, igual ao Discord), com **contador de espectadores** 👁 —
  aparece no quadro e na lista da sala. Conta quem está na sala
  assistindo; quem aperta "Parar de assistir" sai da contagem e volta
  ao reabrir. Quem transmite também vê quantos estão assistindo
- **Qualidade da conexão por pessoa**: bolinha verde/amarela/vermelha ao
  lado do nome na lista da sala e no quadro do palco, com ping (ms) e
  perda de pacotes (%) ao passar o mouse. É a qualidade da **sua**
  conexão com aquela pessoa, medida a cada ~3 segundos; cinza =
  ainda medindo
- **Soundboard** 🎛️ (botão nos controles do palco): buzina, palmas, vaia,
  sininho, erro (buzzer), tambor, apito e risada — sons sintetizados na
  hora, sem arquivos — que tocam para **toda a sala de voz** (quem disparou
  também ouve; quem está fora não ouve nem dispara). Mostra quem tocou.
  Tem cooldown de 2 segundos por pessoa e teto por sala contra spam.
  Liga/desliga e volume próprios em Configurações → Soundboard.
  Ensurdecido, você não ouve o soundboard
- **Sons estilo Discord** (gerados na hora, sem arquivos): entrar/sair da
  sala de voz (você e os outros), mutar/desmutar, ensurdecer/
  desensurdecer, menção a você e mensagem em canal que não está em foco.
  Ensurdecido, você não ouve os sons dos outros. Liga/desliga e volume
  em Configurações → Sons

### Configurações (⚙️) — aplicadas de verdade e salvas no navegador
- Seleção de **microfone**, **alto-falante/fone** e **câmera**
  (a saída de áudio depende do navegador: Chrome/Edge permitem escolher;
  Firefox não — nesse caso sai pelo dispositivo padrão do sistema)
- Volume de entrada (seu microfone) e de saída
- **Cancelamento de eco**, **supressão de ruído** e **ganho automático**,
  ligáveis/desligáveis sem reconectar. Honestidade: a supressão de ruído é a
  **do navegador** (a mesma base que o Discord usa no navegador) — não é o
  Krisp proprietário do Discord instalado, mas funciona bem
- **Atividade de voz** com sensibilidade ajustável, ou
  **apertar para falar** com atalho configurável: clique no botão do atalho
  e aperte uma **tecla do teclado** ou um **botão do mouse** — **Mouse 3**
  (botão do meio), **Mouse 4** e **Mouse 5** (laterais) e **Mouse 2**
  (direito) funcionam, igual ao Discord; só o botão esquerdo não pode,
  porque é o clique normal da tela. Usar os laterais como PTT não faz o
  navegador voltar/avançar de página. E tem o **atraso ao soltar**
  configurável de 0 a 2000 ms — depois que você solta a tecla/botão, o
  microfone continua aberto por esse tempo para não cortar o fim da frase
- **Atalhos de mutar e de ensurdecer** configuráveis (tecla ou
  Mouse 2/3/4/5, igual ao apertar para falar), em Configurações →
  Atalhos. Não pode repetir o atalho do apertar para falar nem o outro
  atalho (avisa e não salva). Começam sem atalho; durante a captura,
  **Delete** apaga e **Esc** cancela. Digitando no chat, a tecla não
  dispara
- **Sons**: ligar/desligar, volume e botão de testar
- **Qualidade de voz**: bitrate do seu microfone (32/64/96/128 kbps, padrão
  64) aplicado sem reconectar, inclusive para quem entrar depois. **Modo
  música**: áudio da tela em **estéreo** com bitrate alto (128–256 kbps) —
  o estéreo é pedido ao navegador via SDP (opus `stereo=1`) e o bitrate via
  `setParameters`; se a fonte for mono ou o navegador não colaborar, sai
  mono mesmo, sem quebrar a chamada. **Voz em estéreo** opcional
  (experimental, combine com bitrate 96+). Lembre: na malha P2P cada pessoa
  recebe uma cópia, então bitrate alto × muita gente pesa no upload
- **Testar microfone com retorno** (Configurações → Voz e vídeo): toca
  sua voz de volta no alto-falante escolhido, com o processamento atual
  (eco/ruído/AGC) e medidor de nível — só para você, sem enviar para
  ninguém e sem derrubar a chamada em andamento. Use **fone**: sem fone
  dá eco/apito. Para sozinho ao fechar as configurações ou trocar de
  dispositivo. E teste de câmera
- Trocar o apelido
- **Tema** (igual à tela de temas do Discord): em Configurações → Tema,
  clique numa amostra e o tema **aplica na hora**, sem precisar salvar.
  Temas padrão: **Claro**, **Cinza**, **Escuro**, **Ônix** (preto de
  verdade — é o padrão de quem nunca escolheu) e **Mesmo do dispositivo**
  (segue o claro/escuro do sistema e troca junto com ele). E 16 **temas
  coloridos** em degradê: Menta, Pôr do sol, Lavanda, Algodão-doce, Limão,
  Céu, Areia e Rosa pastel (claros) e Crepúsculo, Neon, Floresta, Vinho,
  Oceano profundo, Ametista, Terra e Azul royal (escuros). O tema é
  **local**: fica salvo no navegador de cada pessoa e não muda para os
  outros — cada amigo escolhe o dele
- **Acessibilidade** (Configurações → Aparência, salva localmente):
  tamanho da fonte das mensagens (12–20px), densidade
  confortável/compacta e reduzir animações (também respeita o
  `prefers-reduced-motion` do sistema). Funciona em todos os temas

### 👑 Poderes de dono
- Existem se o servidor for iniciado com a variável **`FST_DONO_SENHA`**
  (veja abaixo) ou se uma senha de dono foi salva no painel do admin.
  **Sem nenhuma das duas, ninguém é dono e nada muda.** Com ela, entre
  como dono na tela de entrada ("Entrar como dono") ou em Configurações →
  Dono do servidor. A senha fica só na aba (sessionStorage), nunca salva de
  forma permanente no navegador; o servidor confere e marca sua presença
- O dono tem **coroa 👑 e nome dourado** nos membros, na sala, no palco e
  no chat
- Clicando numa pessoa, o dono pode: **mutar forçado** e **ensurdecer
  forçado** (estilo Discord: o alvo vê o aviso e **não desfaz sozinho** —
  só o dono libera), **mover** para outra sala de voz e **desconectar da
  voz**, **expulsar** (desconecta e barra a volta por 30 minutos) e
  **banir** (persistido; lista de banidos e desbanir em Configurações →
  Dono, junto do **registro de ações do dono**). No chat, o dono
  **apaga qualquer mensagem**. No **⋯** ao lado de
  um canal, **renomeia** e **apaga** o canal (texto ou voz; quem está na
  voz apagada sai; o último canal de texto não pode ser apagado)
- **Mutar forçado vale para os ouvintes**: quem foi mutado (ou
  ensurdecido) pelo dono fica mudo **para todo mundo** — os outros
  clientes calam a voz e o áudio da tela dessa pessoa pelo estado
  autoritativo do servidor, reaplicado ao entrar na sala e ao
  reconectar, com selo 👑🔇 no quadro. Nem um cliente modificado da
  própria pessoa consegue se fazer ouvir. O soundboard dela também não
  toca. Limite honesto do **ensurdecer forçado**: ensurdecer é local por
  natureza (o áudio já chegou no aparelho dela) — um cliente modificado
  ainda ouviria os outros; o que vale para todos é o **mute**
- Na aba Dono também fica o **resgate de código pessoal**: lista de
  apelidos protegidos e remoção do código de quem esqueceu (registrado
  no log)
- Tudo é validado no servidor: não-dono que tentar é recusado, e um dono
  não pode agir sobre outro dono

### 👑 Painel do admin
- Quem entrou como dono ganha o botão **👑 Admin** no topo (e em
  Configurações → Dono do servidor). Abre uma tela grande estilo
  Discord, com abas laterais — funciona no app de PC, no navegador e
  no celular; **Esc** fecha. Quem não é dono não vê o botão e o
  servidor recusa qualquer pedido do painel
- **Visão geral**: tempo ligado, versão, online agora (pessoas e
  sessões), em voz, transmitindo, pessoas conhecidas, mensagens
  (canais e DMs), canais, tamanho do `data.json` e da pasta `uploads`
- **Pessoas**: todo mundo que já entrou (online e offline), com sala
  de voz, código pessoal, banido/expulso e mutado pelo dono. Ações:
  mutar/ensurdecer e liberar, mover de sala, tirar da voz,
  desconectar do servidor, expulsar por 30 min, banir com motivo,
  desbanir e remover código pessoal — com confirmação nas destrutivas
- **Canais**: texto/voz com nº de mensagens ou ocupantes; criar,
  renomear e apagar (o último canal de texto não pode ser apagado)
- **Registro**: ações do dono com busca por texto, atualizado ao abrir
- **Cargos**: criar/editar/apagar cargos (nome + cor + **permissões**,
  veja a seção 2.2.0 abaixo) e atribuir na aba **Pessoas** (um cargo
  por pessoa). O nome aparece na cor do cargo com uma etiqueta ao
  lado — na lista de membros, no chat, na sala de voz e nos quadros.
  Cargo sem permissão marcada continua só visual
- **Servidor**: aviso para todo mundo (faixa na tela de todos +
  registro), troca das senhas de entrada e de dono pela tela e
  backup num clique
- **Nome e ícone do servidor** (aba Servidor): nome, subtítulo e ícone
  editáveis, valendo para todo mundo na hora (barra lateral, tela de
  entrada e título da aba). O ícone é validado igual à foto de perfil
  (png/jpg/webp até 1 MB) e só o dono troca
- **Mensagem de boas-vindas** (aba Servidor): quando um apelido entra
  pela **primeira vez**, o servidor posta uma mensagem do sistema no
  canal escolhido (padrão `#geral`), com texto editável usando
  `{nome}` para o apelido. Dá para desligar. Quem já usava o FST não
  recebe boas-vindas retroativas
- **Regras do servidor** (aba Servidor): texto editável (aceita
  formatação), liga/desliga. Ligadas, quem nunca aceitou a versão
  atual vê a tela de regras ao entrar e só conversa/entra na voz
  depois de clicar em **Entendi e aceito** — o aceite fica registrado
  por apelido. **Editar o texto sozinho não pede aceite novo de
  ninguém** — para exigir de todo mundo, marque **pedir aceite de
  novo** ao salvar (religar as regras depois de desligadas também
  pede). Quem estiver na voz/chamada quando o aceite novo for
  pedido **continua lá** e aceita ao sair. O dono nunca fica
  travado. Desligadas por padrão:
  atualizar o FST não trava ninguém
- **Sala AFK automática** (aba Servidor): existe uma sala de voz
  **💤 AFK** (criada sozinha se não houver; dá para marcar outra sala
  como AFK na aba Canais ou na aba Servidor). Quem ficar **mudo por
  1 hora contínua** em voz (ensurdecido também conta; desmutar zera o
  relógio; tempo configurável de 1 min a 24 h, ou desligar) é movido
  para ela pelo servidor, recebe um aviso e fica no registro. Quem já
  está no AFK não é movido de novo. **Na sala AFK a pessoa fica
  totalmente mutada** (💤🔇): ninguém ouve ela (voz e áudio de tela),
  ela não ouve ninguém, câmera/tela desligam e o soundboard não toca
  — vale para quem caiu pelo tempo, entrou manualmente ou foi movido
  para lá, e o estado é do servidor (cliente modificado não se faz
  ouvir). Ao sair para outra sala, o mute do AFK sai sozinho, sem
  mexer em mute do dono nem castigo
- **Senhas pela tela**: guardadas só como **hash com salt** no
  `data.json`, nunca em texto puro, e trocar exige digitar a senha de
  dono atual. **Precedência**: se o `.bat` define `FST_SENHA` /
  `FST_DONO_SENHA`, a variável **manda enquanto existir**; a senha
  salva no painel fica guardada e passa a valer quando a variável sair
  do `.bat` e o servidor reiniciar. Sem a variável, a troca vale na
  hora para as próximas entradas (quem já está dentro continua). A
  senha de entrada pode ser removida; a de dono, não
- **Backup**: baixa uma cópia dos dados **sem os hashes** de código
  pessoal e das senhas, por um link de uso único que vence em 5
  minutos e só uma sessão de dono gera. O arquivo contém mensagens e
  DMs — guarde com cuidado. Não é um backup restaurável com um clique:
  é a cópia dos dados para guardar/recuperar manualmente

### 🛡️ Permissões, canais privados e moderação (2.2.0)
- **Permissões por cargo** (painel → **Cargos**, só o dono edita):
  🔒 ver todos os canais privados · 🗑️ apagar mensagens dos outros ·
  📌 fixar mensagens · 🔊 mover/desconectar da voz e mutar forçado ·
  🚪 expulsar · ⏳ castigo temporário e modo lento · 💬 gerenciar
  canais e categorias. O dono sempre pode tudo. Quem tem alguma
  permissão é **moderador**: ganha o botão 🛡️ Admin limitado ao que
  pode (pessoas/canais/registro), mas **não** vê senhas, backup,
  sessões, automod nem configurações do servidor — isso segue só dono.
  Tudo é conferido **no servidor**; cliente modificado não ganha poder
- ⚠️ A permissão vale para o **apelido**. Quem tiver cargo com poder
  deve criar um **código pessoal** (Configurações → Conta), senão
  qualquer um entra com o apelido dele e usa o poder
- **Canais privados** 🔒 (texto e voz; ⋯ do canal ou painel → Canais):
  escolha quais cargos podem ver/entrar. Quem não tem acesso **não vê
  o canal na lista, não recebe as mensagens, não posta e não entra na
  voz** — validado no servidor. A sala AFK não pode ser privada.
  Limite honesto: o **link direto de um anexo** (URL com id aleatório)
  continua abrindo para quem tiver o link — não compartilhe anexo de
  canal privado fora dele
- **Regra de transição**: enquanto **nenhum** cargo tiver "fixar" ou
  "gerenciar canais", fixar e criar canal seguem como sempre (todo
  mundo). Ao conceder a permissão a algum cargo, só dono/quem tem
  passa a poder. Sem permissões configuradas, nada muda no uso
- **Castigo temporário** (⏳, clique na pessoa ou painel → Pessoas):
  de 1 minuto a 7 dias, com motivo. A pessoa não posta, não manda DM,
  não reage e **ninguém ouve ela na voz**; vê o prazo/motivo, ganha
  selo ⏳ visível, persiste se reconectar (por apelido) e pode ser
  removido antes. Fica no registro
- **Modo lento** 🐌 por canal de texto (⋯ do canal): segundos entre
  mensagens por pessoa (0 desliga), imposto pelo servidor com aviso
  de espera; dono/moderadores isentos; selo no canal
- **Automod** (painel → Servidor, só dono): palavras/frases proibidas
  (ignora maiúsculas/acentos; apagar+avisar ou só registrar),
  bloqueio de links para quem não tem cargo e anti-flood (X mensagens
  em Y segundos = pausa curta). Dono/moderadores isentos. **Tudo fica
  no Registro** — nada é apagado em silêncio
- **Sessões** (painel → Sessões, só dono): conexões abertas com
  apelido, desde quando, aparelho/navegador resumido, IP mascarado,
  sala de voz e dono/moderador. **Derrubar sessão** desconecta só
  aquela conexão, sem banir; fica no registro
- **Arquivos e cota** (painel → Servidor, só dono): peso da pasta
  `uploads` por tipo (anexos/avatares/banners/ícone), **limpar
  órfãos** com prévia e confirmação (nunca apaga arquivo referenciado
  por mensagem/perfil/servidor; apagar mensagem com anexo remove o
  arquivo se ninguém mais referencia) e **cota total** configurável
  (padrão 2 GB; ao estourar, envio novo é recusado com aviso, sem
  apagar nada sozinho)

### ▶ YouTube juntos
- Botão **▶ YouTube juntos** → cole qualquer link (`youtube.com/watch`,
  `youtu.be`, `shorts`, `live`, com ou sem `?t=1m30s`) → **Tocar agora**
  toca para **todo mundo**, sincronizado pelo servidor
- **Pausar, dar play e adiantar/voltar vale para todos**
- Quem entra depois cai na posição certa; uma correção automática mantém
  todo mundo junto se alguém atrasar
- **Fila de vídeos** (botão ＋ Fila), pular (⏭), remover da fila e parar (⏹)
- O **volume do vídeo é individual**: cada um ajusta o seu, nunca muda o dos
  outros
- O YouTube também mora no palco (centro, tela toda). Botão **▦** foca ele
  grande ou volta à grade; **⛶** é tela cheia; **✕** **fecha o YouTube
  só para você**: o player é destruído neste aparelho (sem rede/CPU/
  áudio aqui) e continua tocando sincronizado para os outros — para
  reabrir já no tempo atual, botão **▶ Assistir YouTube** na faixa que
  fica no palco, ou o botão **▶ YouTube juntos** no topo. Pausar no
  player e **⏹** continuam valendo **para todos**
- Observação: alguns vídeos têm a incorporação bloqueada pelo dono (o player
  avisa) — nesses, não há o que fazer além de escolher outro vídeo

### 📱 Celular instalável (PWA) e página sempre nova
- No celular, o FST vira **aplicativo na tela inicial**, sem loja:
  **Android (Chrome)**: abra o link do servidor → menu **⋮** →
  **Instalar aplicativo** (ou "Adicionar à tela inicial").
  **iPhone (Safari)**: abra o link → botão **Compartilhar** →
  **Adicionar à Tela de Início**. Abre em tela cheia, com a logo do FST
  e tema preto (Ônix)
- ⚠️ Limite honesto do link do túnel: o link `trycloudflare.com` **muda a
  cada ligação** do servidor, e o ícone instalado aponta para o endereço
  da instalação. Se o link mudar, ao abrir o ícone aparece a tela
  "FST fora do ar", que **procura sozinha o link atual** publicado no
  repositório (o mesmo que o app de PC usa) e redireciona para ele. Com
  endereço fixo (DuckDNS/domínio próprio), o ícone fica permanente
- **Página sempre nova**: depois de atualizar o servidor, ninguém fica
  com a página velha em cache — página e arquivos vão com
  `no-cache` + ETag (revalida sempre; se nada mudou, responde 304 sem
  baixar de novo), inclusive atrás do túnel e no app de PC. O service
  worker do PWA **não** guarda a página em cache, de propósito.
  Os arquivos do cliente **não são minificados** na publicação, de
  propósito: o hash CSP do script inline, o ETag e os testes que
  leem os arquivos assumem os bytes como estão no repositório;
  minificar exigiria refazer os três juntos (ganho pequeno atrás
  do túnel, risco de quebrar a página de todo mundo)

### 🎙️ Ruído forte, jogo, chamada DM e push (2.3.0)

- **Supressão de ruído forte (RNNoise)** — Configurações → Voz e
  vídeo → Processamento de voz, **desligada por padrão**. Estilo Krisp:
  apaga teclado/ventilador/fundo rodando **100% no aparelho de cada
  pessoa** (AudioWorklet + WebAssembly servidos pelo próprio servidor
  FST, sem CDN e sem nuvem; procedência/licenças em
  `web/rnnoise-LICENSE.txt`). Substitui a supressão do navegador
  enquanto ligada, vale no testar microfone e com PTT, e **não** entra
  no modo música/voz em estéreo. Custo aproximado: um quadro de 10 ms
  por vez, fração de um núcleo moderno — bem menos que o jogo aberto.
  Exige navegador com AudioWorklet a 48 kHz; se não carregar, avisa e
  segue com a supressão comum
- **Presença automática de jogo** — Configurações → Outros,
  **desligada por padrão**. Só no **aplicativo de PC** (Windows): ele
  procura os jogos da turma abertos (checagem espaçada quando nada
  muda, ver 2.4.0) (Lost Ark, Rust,
  Dota 2, CS2, mais os extras que você listar como
  `Nome=processo.exe`) e mostra **"🎮 jogando X há Y"** na lista de
  membros/perfil. No navegador/celular nada é detectado, e a atividade
  manual continua valendo quando nenhum jogo está aberto. Limite
  honesto: é pelo nome do processo — jogo aberto minimizado conta, e
  processo com nome diferente do esperado não é achado
- **Chamada direta pela DM** — botão **📞 Ligar** no topo da conversa
  DM: toca com som e janela de atender/recusar (com ou sem câmera),
  timeout de 30s, ocupado/recusado/sem resposta com aviso claro.
  Aceitando, os dois caem numa **sala temporária só deles** (não entra
  na lista de canais e terceiros não veem nem entram). Quem está em
  outra sala de voz recebe o aviso sem ser arrancado dela; atender
  move para a chamada. Castigo temporário impede ligar
- **Notificação push no celular** — Configurações → Outros → **Ativar
  notificações neste aparelho** (+ botão de teste). Menção, DM e
  chamada chegam **com o FST fechado**, enviadas pelo servidor do FST
  direto ao serviço de push do aparelho (Web Push/VAPID, payload
  cifrado ponta a ponta, sem serviço pago; dependências novas no
  servidor: `p256` e `aes-gcm`, e o POST sai pelo `curl` do sistema).
  Só avisa quem está **offline** e agrupa para não spammar (no máximo
  1 a cada 20s por pessoa/tipo). Limites honestos:
  - **Android/Chrome**: funciona bem com o PWA instalado ou no navegador
  - **iPhone**: exige o FST **instalado na tela inicial** (iOS 16.4+) e
    ativar por lá; a Apple pode atrasar/limitar notificações
  - Tudo depende do **PC do servidor ligado**; a inscrição é por
    endereço/origem — se o link do túnel mudar, pode precisar ativar
    de novo no aparelho. Chave privada VAPID e inscrições ficam só no
    `data.json` do servidor e **não vão no backup** do painel — por
    isso, ao restaurar um backup (chave nova no servidor), a inscrição
    antiga do aparelho é detectada e **refeita sozinha** ao abrir o
    FST, em vez de parecer ativada e nunca receber (2.17.0). Se o
    navegador bloquear o armazenamento local, o FST abre mesmo assim
    e avisa que apelido/configurações não ficam salvos no aparelho.

### 🪶 Segurança e leveza (2.4.0)

- **cloudflared de versão fixa e conferida** — os scripts de link não
  baixam mais o "latest": baixam a versão **2026.12.2** do endereço
  oficial e conferem o **SHA-256** contra o valor fixado no script
  antes de rodar. Se não conferir, apaga, avisa e **não roda** o túnel
  (o servidor local sobe mesmo assim). O cloudflared antigo que já
  estava na pasta é rebaixado e conferido na primeira ligação. Para
  atualizar no futuro, troque versão **e** hash juntos nos scripts
  pelos da página oficial da release nova (instruções no topo de cada
  script)
- **Entradas recentes e alerta de aparelho novo** — painel do admin →
  **Sessões** lista as últimas 200 entradas (apelido, quando,
  aparelho/navegador resumido, IP mascarado — nunca o IP inteiro).
  Apelido conhecido entrando de um aparelho nunca visto fica
  **destacado** e o dono online recebe aviso na hora. O aparelho é o
  id estável que já fica guardado no navegador/app de cada um +
  navegador resumido; primeiro aparelho de cada apelido não alerta.
  Entradas e aparelhos **não vão no backup** do painel
- **Entrada mais rápida (histórico sob demanda)** — ao conectar, o
  servidor manda só o histórico do canal/DM aberto (mais contagens do
  resto); abrir outro canal, o chat da sala de voz ou uma DM carrega o
  histórico dela na hora, com "Carregando histórico…". Não-lidas,
  busca, fixadas e canal privado continuam valendo, e reconectar não
  duplica nem perde mensagem. Num cenário com 3 canais de 500
  mensagens, o pacote de entrada caiu de ~386 KB de histórico para
  ~5 KB de welcome (~99% menor; o canal aberto continua vindo inteiro)
- **Salvamento em lote sem travar** — mudanças gravam no `data.json`
  no máximo a cada ~2s (rajada de mensagens vira uma gravação só),
  sempre de forma atômica (temporário + rename: cair no meio não
  corrompe). Ação crítica (banir, senha, cargo/permissão, registro do
  dono) grava na hora, e **Ctrl+C grava o que estiver pendente antes
  de sair**. Limite honesto: se o processo cair de repente (queda de
  energia, fechar à força), perde no máximo os últimos ~2s
- **Tela adaptativa por espectador** — além do teto dividido pelo
  número de espectadores, quem está assistindo com conexão fraca
  (ping/perda medidos na conexão com ele) recebe a tela em qualidade
  menor **só ele**, sem derrubar os outros; desce rápido, sobe
  devagar para não oscilar, nunca acima do preset escolhido. Limite
  da malha: continua sendo uma cópia por espectador saindo do seu PC
- **App de PC mais leve parado** — presença de jogo espaça as
  checagens quando nada muda (desligada 60s sem rodar `tasklist`,
  ligada sem jogo 30s, com jogo estável 45s; abrir/fechar jogo
  aparece em até ~30–45s), a busca do link espaça para 60s depois de
  ~5 min sem achar o servidor, e a checagem de atualização segue a
  cada 30 min num único sono, sem acordar no meio

### 🩹 Correções de tela e YouTube (2.4.2)

- **Voltar para a sala com live rolando** — quem sai e volta (ou
  desconecta/reconecta, ou entra com a transmissão já em andamento)
  vê o quadro com **prévia + botão Assistir** mesmo antes de a
  trilha chegar; clicar pede reanúncio/renegociação ao transmissor
  e abre vídeo/áudio contando como espectador. Sair da sala apaga a
  memória da live, a sinalização é processada em ordem por peer e
  o áudio da tela que chega antes do anúncio não é mais confundido
  com microfone
- **Fechar o YouTube fecha de verdade (só para você)** — o **✕**
  destrói o iframe do player neste aparelho: sem rede, CPU ou áudio
  do YouTube aqui, sem pausar/parar para os outros. Reabrir recria
  o player já sincronizado no tempo/estado atual do servidor
- **Pausar/soltar rápido vale o último clique** — a janela anti-eco
  só ignora o evento que repete o estado aplicado pela
  sincronização; clique rápido no sentido contrário (e seek rápido)
  é enviado, sem ser engolido nem desfeito pela correção de deriva
- **Caça a errinhos da mesma família** — ação rápida engolida,
  estado velho ao sair/voltar/reconectar e vazamento de recurso
  foram corrigidos em voz/tela/chamada, chat/painel, servidor e
  app de PC: entrar/sair de sala e ligar câmera/tela rápido não
  ressuscita nem vaza stream, chamada DM confere o id, rascunho é
  por conversa, anexo vai para o destino escolhido, código pessoal
  só salva após confirmação, canal privado não vaza para moderador
  sem acesso nem para socket sem login, sessão zumbi expira,
  mute do dono sobrevive à reconexão, automod conta só mensagem
  aceita e casa palavra inteira, `data.json` corrompido é
  preservado, presença de jogo volta ao religar e PTT não fica
  preso ao trocar o atalho

### 🔔 Menções, não-lidas offline e prévia de link (2.5.0)

- **Caixa de menções** — botão **@ Menções** no topo, com contador de
  não-lidas: últimas 100 menções a você no histórico guardado
  (canal, autor, trecho e quando), só de canal que você pode ver —
  menção em canal privado sem acesso não aparece. Clicar vai até a
  mensagem e marca como lida **neste aparelho**; tem "marcar todas
  como lidas". A fronteira de palavra vale no servidor também
  (`@Rafael2` não acorda o Rafael, nem no push)
- **Não-lidas com o app fechado** — cada aparelho guarda a última
  leitura por canal/DM e manda no hello; o servidor conta o que
  chegou depois, então abrir o app (ou voltar para a aba escondida)
  já mostra os contadores certos, com **@** de destaque onde
  mencionaram você. Abrir o canal/DM zera; a própria mensagem e
  boas-vindas do sistema não contam (sistema só conta se mencionar
  você). Aparelho novo começa do zero, sem inundar com o histórico.
  Limite: é por aparelho — ler no PC não zera no celular
- **Prévia de link estilo Discord** — mensagem (canal ou DM) com
  link mostra cartão com título, descrição, imagem e domínio. Quem
  busca a página é o **servidor**, fora do caminho da mensagem
  (postar não espera; falha = sem cartão, mensagem normal), com
  travas anti-SSRF: só http/https na porta padrão, sem
  usuário/senha na URL, host resolvendo **só** para IP público
  (localhost, rede local e metadata barrados, também após
  redirecionamento — no máximo 3 saltos revalidados), IP fixado na
  busca contra DNS rebinding, sem proxy, sem cookies, timeout de
  5s, teto de 256 KB, só HTML, cache por URL. A imagem do cartão
  carrega direto no aparelho de quem lê, com `no-referrer` e lazy
  (não passa pelo PC do dono). YouTube não ganha cartão (já tem o
  player), link em bloco de código também não, e o dono desliga no
  **painel Admin → Servidor → Prévia de link** (vale para mensagem
  nova; cartão já feito fica). Editar a mensagem apaga o cartão
  velho e busca o do texto novo
- **Errinhos** — reação com clique duplo não alterna duas vezes: o
  estado pretendido aparece na hora (chip tracejado "enviando…") e
  a trava por mensagem+emoji segura o segundo clique até o
  servidor refletir; editar mensagem usa caixa de várias linhas
  (**Enter** salva, **Shift+Enter** quebra linha, **Esc** cancela),
  sem achatar o texto

---

### 🔐 Identidade do aparelho, envio só p/ quem assiste e celular (2.6.0)

- **Segredo de aparelho** — o `user_id` que aparece na presença e nas
  mensagens é público e, sozinho, não prova nada. Na primeira entrada
  o servidor emite um **token aleatório** para aquele aparelho
  (guardado só como hash no servidor e só no navegador do aparelho),
  entregue uma vez no welcome e apresentado no hello das próximas
  entradas. Editar/apagar a própria mensagem, reagir como você e
  enviar anexo com o seu `user_id` exigem esse aparelho provado:
  copiar o `user_id` de alguém para outro navegador entra com uma
  identidade **nova** (avisada na tela), sem tocar nas mensagens da
  pessoa. Aparelho antigo sem segredo recebe um na primeira entrada
  (migração automática, `data.json` antigo abre sem fazer nada) e o
  segredo **nunca** vai em presença, mensagem ou backup. Se o
  aparelho trocar/limpar os dados, o dono usa **Painel → Pessoas →
  Resetar segredo do aparelho** (as sessões daquele aparelho caem e a
  próxima entrada recebe um segredo novo). Limite honesto: na
  migração, o primeiro aparelho que apresentar um `user_id` ainda sem
  segredo o reivindica — com código pessoal, só depois de provar o
  código. E quem tem o navegador desbloqueado tem o segredo dele.
- **TURN só depois do login** — o `/api/config` público entrega só
  STUN; a credencial TURN chega no welcome, depois de autenticar.
- **Moderador recebe só o que a permissão exige** — o payload do
  painel para moderador não traz motivos de banimento/castigo,
  `user_id`s, total de DMs, tamanho do `data.json`/uploads nem o
  status invisível dos outros (aparece offline). Expulsar/castigar
  pelo painel funciona pela sessão online ou pelo apelido.
- **Trocar senha derruba sessão** — trocar/remover a senha do
  servidor derruba todas as outras sessões (quem trocou continua e a
  tela de entrada explica o motivo, sem reconectar com a senha
  velha); trocar a senha de dono derruba as outras sessões de dono
  (membros ficam). Trocar/remover o próprio código pessoal também
  derruba as outras sessões daquele apelido. Exceção honesta: se a
  senha vigente vem da variável do `.bat` (`FST_SENHA`/
  `FST_DONO_SENHA`), ela continua mandando enquanto existir — o
  painel guarda o hash, avisa e ninguém cai na hora.
- **Painel sem apagar edição** — snapshot novo redesenhando o admin
  não apaga o que está sendo digitado: cargo (nome/cor/permissões),
  categoria nova e qualquer campo em foco ou já mexido são
  preservados (por chave estável, não pela posição na lista).
- **Card de castigos certo** — servidor e cliente divergiam no nome
  do campo (`timeouts` × `active_timeouts`) e o card mostrava sempre
  0; corrigido. Na mesma família, o castigo pelo painel respeita a
  duração pedida (antes era sempre 10 min).
- **Tela e câmera só para quem assiste** — quem não clicou
  **Assistir** não recebe a trilha de vídeo da tela (nem o áudio da
  tela): só a prévia miniatura, que continua para a sala. **0
  assistindo = 0 envio de vídeo**; quem clica depois recebe na hora;
  o teto de upload é recalculado pelos espectadores reais. A câmera
  continua automática para quem está na sala vendo a grade (sem
  clique extra), mas só é enviada para quem está vendo o quadro
  dela: **Parar de assistir** corta o envio, e o quadro vira um
  **Assistir** para voltar. Quem está no AFK não recebe nem tela nem
  câmera. (Cliente antigo ainda aberto pode continuar enviando como
  antes até atualizar a página.)
- **Adaptação na direção certa** — a qualidade da tela cai/sobe pela
  perda que o **espectador relata** do que recebe de você
  (remote-inbound do seu vídeo), não pela perda do que você recebe
  dele. A bolinha de qualidade continua medindo a sua recepção.
- **Aviso de eco** — compartilhar tela com áudio do sistema avisa
  (sem bloquear): se a tela tiver a voz da sala ou o som sair na
  caixinha, a transmissão pode capturar a voz da galera e devolver
  eco. Use fone ou compartilhe só a janela do jogo/vídeo.
- **AFK não ouve soundboard** — o servidor nem entrega o som para
  quem está no AFK (vale também para sala marcada AFK, não só a
  configurada), e os sons de entrar/sair da sala já eram barrados.
  Sons de mensagem/menção do chat continuam (não são som da sala).
- **Celular** — na voz, o FST pede **wake lock** (tela acesa enquanto
  está na voz; solta ao sair e repega ao voltar para a aba) e usa
  **MediaSession** onde a plataforma permite (controles do sistema:
  play/pause muta/desmuta, stop sai da voz). Onde não dá, avisa
  claro na entrada da voz: no Safari/iPhone não há compartilhar tela
  e a voz pode suspender ao bloquear o aparelho ou trocar de app —
  wake lock/MediaSession não garantem voz em segundo plano no iOS.

---

### 💬 Chat do dia a dia (2.7.0)

- **Caixa multilinha** — **Enter** envia, **Shift+Enter** quebra
  linha, colar texto de várias linhas preserva; a caixa cresce até
  ~6 linhas com rolagem interna. Vale em canal, DM e chat da sala.
- **Rolagem que não se perde** — mensagem nova não arrasta quem lê
  histórico (botão "N novas mensagens ↓"), re-render preserva
  rolagem, edição aberta e spoiler revelado, e imagem reserva
  espaço para a tela não pular.
- **DM completa** — reagir, responder, editar, apagar a própria,
  fixar e buscar na DM, igual ao canal.
- **Texto não some** — se o servidor recusar (automod, modo lento,
  castigo), o texto volta para a caixa (ou vira rascunho do destino)
  com o motivo.
- **Quem reagiu** — passar o mouse/segurar o chip da reação mostra
  os apelidos.
- **Responder avisa o autor** — menção, som, push e caixa de
  menções, sem duplicar se já mencionou com @.
- **Rascunho guardado** — por canal/DM/sala, neste aparelho,
  sobrevive fechar e abrir, com ✏️ na lista.
- **Silenciar** — canal (🔕), pessoa, ou canal "só menções" pelo
  menu ⋯; som/toast/push respeitam, contadores continuam. Vale
  para o apelido em todos os aparelhos.
- **Offline visíveis** — seção Offline na lista de membros (perfil
  e DM clicáveis, "visto por último"); lista de DMs por conversa
  recente, com prévia, horário e ✕ para fechar neste aparelho.
- **Trocar de apelido avisa** o que fica no apelido velho (perfil,
  cargo, DMs, código pessoal, silêncios) antes de confirmar.

---

### 🛠️ Servidor e funções (2.8.0)

- **YouTube com freio** — parar (⏹) pede confirmação só quando há
  fila ou o vídeo é de outra pessoa; vídeo com incorporação
  bloqueada avisa e pula sozinho; a fila mostra o título do vídeo.
- **@todos e @cargo avisam de verdade** — som, push, caixa de
  menções e não-lidas; quem não é dono/moderador confirma antes de
  avisar todo mundo. Cargo com espaço chama sem espaço
  (`Mod Chefe` = `@ModChefe`).
- **Volume da transmissão separado** do volume da voz, por pessoa,
  e **ducking**: tela/YouTube abaixam sozinhos quando alguém fala
  (configurável em Configurações → Sons; a voz nunca abaixa).
- **Limite e bitrate por sala de voz** — no painel, por canal;
  sala cheia avisa claro e o bitrate limita o envio de quem está
  nela.
- **Convites individuais** — Painel → Convites (só dono): código com
  validade e número de usos, revogável, mostrado uma vez só; entra
  no campo de senha da tela de entrada e não vira senha permanente.
  Só barra quem não tem convite se houver senha do servidor
  definida.
- **Permissões por canal** — quem pode falar, anexar e compartilhar
  tela em cada canal (nenhum cargo marcado = todos; dono sempre
  pode), e **hierarquia de cargos**: moderador não age em quem tem
  cargo igual ou maior, nem no dono.
- **Diagnóstico de voz** — botão 🩺 no quadro da pessoa: conexão
  direta ou via relay, codec, perda, estado das trilhas e o motivo
  provável de não ouvir, em português simples.

---

### 🎨 Visual novo (2.9.0)

- **Cara de Discord, tema Ônix de sempre** — mensagens agrupadas da
  mesma pessoa, divisor de data e de mensagens novas (selo NOVO),
  emoji sozinho gigante, hora curta e cor do nome sempre legível
  no tema (clareia no escuro, escurece no claro).
- **Ícones de verdade** — um conjunto só, monocromático, no lugar
  dos emojis coloridos dos controles; cabeçalho só com ícones e
  dica rápida ao passar o mouse; YouTube vermelho só quando está
  tocando; badges padronizados.
- **Palco** — avatar que cresce com o quadro, nome em pílula sobre
  o vídeo, controles redondos que aparecem ao passar o mouse (ou
  tocar, no celular) e botão Sair em pílula vermelha.
- **Configurações em tela cheia** — interruptores no lugar das
  caixinhas e **mudou, valeu**: aplica na hora, sem botão de
  salvar (apelido e perfil continuam no botão, para não trocar no
  meio da digitação). Amostra de tema virou miniatura da interface.
- **Celular** — chat em tela cheia e lista de canais em gaveta
  (botão ☰), alvos de toque de 44px e sem zoom automático ao
  digitar no iPhone.
- **Acessibilidade** — foco visível ao navegar por Tab, canais e
  membros ativáveis com Enter/Espaço, barra de rolagem fina no
  tema e login/modais com rótulos e contraste.

---


### 🩹 Correção das Configurações (2.9.1)

- **Configurações opacas de novo** — nos temas degradê a tela cheia
  ficou transparente e o chat aparecia através dela; agora nav e
  corpo usam o fundo sólido do tema, igual à prévia aprovada. O
  painel do admin e os painéis flutuantes (fixadas/busca, ações da
  mensagem) ganharam o mesmo cuidado.
- **Amostras de tema em grade** — os cartões de miniatura tinham
  herdado a largura antiga do seletor de bolinhas e viraram tirinhas
  com nome cortado; agora são cartões regulares com nome inteiro,
  check no selecionado e selo "padrão" no Ônix.
- **Botões no lugar** — "Salvar apelido e perfil" virou botão normal
  dentro da aba Meu perfil (o apelido mudou para essa aba também) e
  a faixa "Fechar" saiu: fecha no ✕ ou no Esc.
- **Coluna confortável e sinal de rolagem** — em tela larga os campos
  esticavam de ponta a ponta e nada indicava mais opções abaixo;
  agora o conteúdo fica numa coluna de até 760px, a barra de rolagem
  está sempre visível e uma pílula "Mais opções abaixo" aparece
  enquanto houver conteúdo escondido, sumindo no fim (Configurações
  e painel do admin; no celular ocupa a largura toda).
- **Sem exemplos nos campos** — Bio, Atividade e Outros jogos para
  detectar não mostram mais texto de exemplo dentro do campo.

---

### 🩹 Soundboard clicável + segurança (2.9.3)

- **Painel acima dos controles** — ao abrir o soundboard na sala de
  voz, os botões de som ficavam atrás dos controles circulares e da
  barra de qualidade da tela, sem dar para clicar. Agora o soundboard
  é um painel flutuante acima da barra de controles (estilo Discord),
  opaco e com sombra; clicar fora, no ✕ ou no Esc fecha, e sair da
  voz também fecha.
- **Rodapé do palco reservado** — a altura real da barra de controles
  (que quebra em mais linhas em janela estreita e no celular) é
  medida e reservada no palco, então volume do quadro, "Parar
  transmissão", tela cheia, o botão "Assistir YouTube" e a base do
  player nunca ficam atrás dos controles. Fixadas, busca, menções,
  emoji e menu de contexto já abriam acima e continuam clicáveis.
- **Site malicioso não conecta** — o WebSocket (e os uploads) agora
  conferem Origin/Host: uma página aberta na aba ao lado não entra no
  seu FST, nem em `localhost`, nem pelo link do túnel. App de PC,
  link do túnel, localhost e rede local continuam como sempre.
  Domínio próprio fora da lista: libere o host **exato** com
  `FST_ALLOWED_HOSTS` (ex.: `fst.meudominio.com`; sem curingas nem
  sufixo de túnel — subdomínio de terceiro apontando para
  `127.0.0.1` não entra mais. O host do link publicado em
  `link-atual.txt` e o domínio do kit nuvem entram sozinhos).
- **Modo link só em loopback** — o servidor escuta só neste PC por
  padrão e o túnel expõe com HTTPS; a rede local não alcança mais o
  servidor por HTTP puro contornando o túnel. O `INICIAR.bat` /
  `./iniciar.sh` (modo casa) abre a rede local explicitamente
  (`FST_LAN=1`) e avisa na tela. `FST_BIND` força um endereço.
- **Push sem SSRF** — o endpoint é parseado de verdade e comparado
  pelo hostname (fragmento/userinfo disfarçado não passa), e o teste
  de notificação tem limite de 1 a cada 30s por apelido.
- **Link publicado sem carona** — o modo link faz commit **só** do
  `link-atual.txt` (arquivo staged alheio não vai junto), o
  `.gitignore` cobre `data.json.*`/backup/`.tmp` e o
  `PUBLICAR-ATUALIZACAO.bat` para se algum arquivo perigoso
  (LIGAR, data.json, chave, .env) estiver no repositório.
- **Upload autentica antes de ler o arquivo** — quem não tem a senha
  não ocupa mais memória com 10 MB; o limite de uploads é por
  apelido+IP (trocar o id não foge do teto).
- **Dono protegido do castigo** — moderador não dá castigo (nem
  expulsa/bane/desconecta) no dono pelo caminho só-apelido, nem com
  o dono offline.
- **"Digitando" só de quem pode** — só quem vê o canal e pode falar
  nele (chat da sala: só quem está na sala); DM só para apelido
  conhecido.
- **Revogar convite derruba na hora** — as sessões dos aparelhos
  vinculados caem ao revogar; para voltar, senha do servidor ou
  convite novo.
- **Primeiro código pessoal protegido** — em apelido que já existia,
  só o aparelho mais antigo dele (ou o dono, ou com liberação do
  dono em Admin → Pessoas → **Liberar código**) define o primeiro
  código. Apelido novo define normalmente; quem já tem código não
  muda nada. Remover o código (resgate) já libera definir outro.
- **Hash forte (Argon2id)** — senha do painel e código pessoal novos
  usam Argon2id; os hashes antigos continuam valendo e migram
  sozinhos no próximo login certo, sem ninguém perceber.

### 📱 Pacote do celular (2.10.0)

- **Gaveta não cobre mais nada** — abrir Configurações pela
  engrenagem dentro da gaveta, menu ⋯ de canal/DM/membro, perfil,
  admin, emoji ou imagem ampliada fecha a gaveta e abre por cima,
  clicável. Vale para todos os modais e menus.
- **Palco e chat como telas alternadas** — no celular, com palco
  ativo (voz, live ou YouTube), aparece a alternância **Palco |
  Chat** no topo, igual à prévia aprovada. Cada um ocupa a tela
  toda, sem controles vazando sobre as mensagens; mensagem nova
  acende o selo no Chat e ele limpa ao abrir. Alternar não sai da
  voz nem para o YouTube/live: o palco só sai da frente.
- **YouTube no celular** — em tela de até 900px o campo de colar o
  link, **Tocar agora**, **+ Fila** e a fila ficam abaixo do player,
  sempre visíveis (antes sumiam). O texto de "nenhum vídeo" aponta
  para o lugar certo do campo.
- **Cabeçalho sem cortar em 360px** — título com reticências, busca
  vira lupa (toca e o campo abre ocupando o cabeçalho, com voltar),
  bolinha de conexão sempre visível e menções/fixadas/membros
  alcançáveis. Membros no celular abrem como painel sobreposto.
- **Ações da mensagem no toque** — um **⋯** discreto por mensagem
  (ou segurar a mensagem) abre a folha de ações de baixo para cima:
  reagir, responder, fixar/desafixar, copiar texto, editar e apagar,
  com alvos grandes. No PC o passar-o-mouse continua como sempre.
- **Configurações estilo Discord no celular** — lista em tela cheia
  (com seu perfil no topo) → página da opção com **‹ voltar**, sem
  espremer menu e conteúdo lado a lado. Aplicar-na-hora,
  interruptores e fundo opaco nos temas degradê continuam; no PC
  nada muda. As abas do admin também ficam em fileira rolável com
  alvos de toque no celular.


### 🧯 Pacote dos travamentos (2.11.0)

Auditoria de estados presos (itens 36–41 e 57–74): nada fica
travado em silêncio — ou destrava sozinho, ou avisa com caminho de
volta.

- **Voz e mídia** — banido/expulso/desconectado pelo dono sai da voz
  na hora e não reentra sozinho no próximo login; castigo para
  câmera/tela/prévia sem tirar da sala, e a presença do servidor
  reconcilia sala velha (36). Arrastar arquivo para fora do chat não
  navega a página nem derruba a call (38). Abrir Configurações não
  pede câmera/microfone — só a aba Voz e vídeo pede, e a escolha
  salva não some sem permissão (39). Troca de mic/câmera e prévia de
  tela assíncronas são revalidadas (geração/sala/stream): captura
  órfã para em vez de ressuscitar (40, 60). Conexão com uma pessoa
  que morre tenta ICE restart e recria o peer com teto, sem precisar
  sair e reentrar (59). Microfone/câmera que some desliga e avisa —
  nenhum outro aparelho abre sozinho; desmutar/ligar tenta de novo
  (74).
- **Rede, chat e push** — todo fetch tem prazo e upload tem botão
  Cancelar: túnel congelado não trava envio, foto, backup nem a tela
  inicial (37). Editor destrava em recusa, queda e prazo, com o
  texto no lugar (57). Histórico que não responde é pedido de novo
  com espera crescente, aviso e botão (58). Apelido/senha/código só
  gravam depois do welcome confirmar a entrada (e senha de dono só
  se entrou como dono) (63). Rascunhos e leitura são separados por
  apelido, com migração do formato antigo (64). Apagar mensagem
  não-lida desconta do contador e sai das menções (65). Fixada
  antiga aparece com conteúdo e dá para desafixar mesmo fora do
  histórico carregado (66). Busca na DM e caixa de menções têm prazo
  e novas tentativas limitadas, com aviso e botão (67). Envio e
  recusa se correlacionam por `client_msg_id`: "ok" repetido
  recusado volta para a caixa, confirmado não volta (68). Contador
  perto do limite de 2000 caracteres e bloqueio claro acima dele —
  colar texto longo não corta em silêncio (69). Push só é "ativado"
  com confirmação do servidor para aquele apelido+inscrição, e a
  rotação da inscrição reenvia sozinha (41). Tocar na notificação
  abre o canal/DM da menção (70).
- **YouTube juntos** — autoplay bloqueado ao recarregar/reconectar
  não fica pausado para sempre nem pausa para todo mundo: tenta
  retomar sincronizado e mostra **▶ Clique para tocar**, que retoma
  na posição do servidor e some ao tocar (61). API do player
  bloqueada tem prazo, novas tentativas limitadas e aviso com
  **Tentar de novo**; player que morre recria do zero. Enviar link
  sem conexão não perde o link (o campo só limpa após enviar, e
  link recusado volta para o campo); clique duplo em adicionar/
  tocar agora não duplica, e pular/remover são idempotentes
  (item_id) (62).
- **Aplicativo de PC** — recarregar a página durante a call não
  adia a atualização para sempre: a página avisa o estado de voz ao
  carregar, no welcome e ao sair, e o app zera o estado a cada
  navegação/recarregamento; voltar para a janela também oferece o
  aviso adiado (71). Conectar um endereço manual que falha retoma a
  busca automática do link no ritmo normal, e endereço HTTPS morto
  nem navega (não cai na página de erro do túnel) (72). Atalho só de
  modificador (Ctrl), combinação (Ctrl+V) ou botão do mouse em
  mutar/ensurdecer é recusado na captura com explicação — o atalho é
  uma tecla só (ou mouse no apertar-para-falar), para funcionar
  igual dentro e fora do app; atalho antigo inválido é avisado em
  vez de morrer em silêncio (73).

### 🛡️ Robustez do servidor (2.12.0)

Auditoria de inundação/abuso e durabilidade (itens 33, 34, 43, 46,
49–55 e 81–86): o servidor aguenta abuso e queda sem perder o
histórico nem travar a turma.

- **Inundação** — teto de conexões (200 no total, 40 sem login),
  prazo de 30s para entrar, limite de eventos por categoria por
  sessão, sinalização WebRTC com teto de tamanho, fila por cliente
  com teto e broadcasts/hello sem clonar o banco inteiro (33).
  Automod agrupa o registro e grava em lote: mensagem barrada em
  rajada não amplifica disco/CPU (34). Prévia de link tem teto de
  buscas simultâneas, deduplica URL em andamento e só mantém imagem
  de host que resolve para IP público (51). Painel do admin monta o
  snapshot fora da trava e sem loops quadráticos (53).
- **Anexos e cota** — cota de uploads por contador persistido com
  reserva atômica (rajada paralela não estoura; reconcilia com o
  disco na subida) (43). Anexo vinculado ao contexto: arquivo de DM
  não republica em canal (nem o contrário, nem por outra pessoa);
  anexo antigo sem vínculo só posta por quem subiu e uma vez no
  contexto (46). Upload é registrado antes de gravar o arquivo e a
  limpeza de órfãos só apaga órfão com mais de 1 hora — upload
  aguardando a mensagem nunca some (55).
- **Apelidos e canais** — tetos/poda de apelidos inventados e mapas
  auxiliares (quem tem código, foto, cargo, é dono ou está banido
  nunca é podado); DM só para apelido conhecido/online/conversa
  existente; criação de canal limitada a 5/hora para quem não é
  dono/moderador (49). Sessão banida/revogada não conclui evento
  que estava esperando trava (54).
- **Durabilidade** — `data.json` gravado com fsync do arquivo e da
  pasta, encerramento gracioso também no SIGTERM (docker stop) e
  trava de instância: dois FST com o mesmo `data.json` não se
  sobrescrevem (o segundo é recusado com explicação; trava de
  processo morto é removida sozinha) (50). Permissão restrita do
  `data.json` onde dá: 0600 no Unix e tentativa via `icacls` no
  Windows (83).
- **Superfície pública** — `/api/config` reduzido ao necessário para
  a tela de entrada (regras/configurações só depois do login; VAPID
  nasce na subida, requisição pública não escreve no banco) (81).
  Headers CSP/anti-iframe/Referrer-Policy/nosniff/Permissions-Policy
  em toda resposta, sem quebrar YouTube, RNNoise, prévia nem anexos
  (82).
- **Kit nuvem e release** — imagem Docker com `curl`/`ca-certificates`,
  proxy confiável atrás do Caddy (`FST_TRUST_PROXY=1`, só com a porta
  fechada) e TURN com credencial temporária por sessão (12h, HMAC;
  o segredo nunca vai para os aparelhos) (52). Workflow com actions
  pinadas por SHA, `npm ci` com lockfile e testes de integração antes
  de assinar/publicar (84). `PREPARAR-GITHUB.bat` não abre a chave no
  Bloco de Notas: copia para a área de transferência e limpa depois
  (85). Instalador da nuvem lê senhas ocultas e grava o `.env` com
  quoting seguro (86). Limites do kit: o TURN anunciado é só UDP
  (o coturn ouve TCP+UDP 3478, mas o servidor aceita uma única
  `FST_TURN_URL`, sem segunda URL `?transport=tcp`; TURNS/TLS não
  configurado) e as senhas do serviço `fst` vão no `environment`
  do compose, visíveis no `docker inspect` para quem tem acesso ao
  Docker (que já equivale a root na VM de um dono só) — o segredo
  do coturn, esse sim, fica fora do comando, no `coturn.conf` 600.

Mudanças visíveis: DM para apelido que nunca entrou é recusada;
anexo não republica em outro contexto; limpeza de órfãos espera 1h;
abrir um segundo FST com o mesmo `data.json` é recusado.

### ✨ Acabamento visual (2.13.0)

Último pacote da auditoria (itens 5, 6, 7, 9, 10, 12–29 e 75–80),
com prévia aprovada. A 2.12.0 não chegou a publicar (o teste da
trava de instância assumia PID 1 vivo, o que não vale no Windows);
a 2.13.0 inclui a robustez do servidor da 2.12.0, a alternância de
tela cheia e a correção desse teste.

- **Palco** — pílula do quadro só com nome, parar e ⋯; volumes,
  diagnóstico e tela cheia moram no menu da pessoa (5). Menu de
  contexto e emoji nascem dentro da tela, com rolagem (6). Aviso
  (toast) não rouba clique (7). No celular, qualidade/áudio da tela
  vão pro menu ⋯ e sobra uma fileira de controles (10). Avatar
  proporcional ao quadro (19) e aviso de sozinho na voz (24).
- **Janela estreita/celular** — membros como painel sobreposto,
  busca em lupa e bolinha de conexão sempre visível (9); alvos de
  toque de 44px (15); safe-area do iPhone (20); login em paisagem
  com Entrar visível e rótulo no campo de dono (28); selo de
  não-lidas no botão da gaveta e Esc fechando menções/gaveta (29).
- **Chat** — caixa de mensagem alinhada com anel de foco (13),
  foco de teclado nos clicáveis e Tab preso no modal (14),
  contraste de texto miúdo e nos degradês (16, 17), reticências
  em vez de estouro (18), estados vazios com cabeçalho do canal
  (24), anexo em tamanho natural (25), agrupada sem degrau (26).
- **Interno** — vazamentos/timers limpos (75), listas reconciliadas
  sem derrubar foco/arrasto (76), categoria dobrada com selo de
  não-lidas (77), marcar como lido sem agressividade (78), painéis
  sempre atualizados (79) e **regras valendo ao vivo** sem
  reconectar (80; desde a 2.15.0, editar o texto não pede aceite
  novo — só marcar "pedir de novo" ou religar).

### 🩹 Correção do palco (2.13.1)

Regressões da 2.13.0 vistas em uso: entrar na voz dava erro
(`isAfkRoom is not defined` — função que faltava, agora definida e
com teste que varre o `app.js` atrás de chamada sem definição); com
1 pessoa o quadro encolhia no canto (a dica de "sozinho na voz"
ocupava uma coluna da grade — agora flutua sobre o palco e o quadro
único volta a ser grande e centrado); a barra de controles quebrava
em linhas empilhadas à esquerda com o Sair cortado (rótulos de
qualidade/áudio carregavam a classe do menu ⋯ — barra volta a ser
uma fileira centrada no desktop, ⋯ só no celular); tooltip do botão
Chat virava coluna de letras (agora pílula horizontal, ancorada nas
bordas); cabeçalho do YouTube juntos cortado dos dois lados (margem
negativa removida; título e volume encolhem sem cortar).


### 🩹 Correções pós-auditoria — pacote 1 (2.14.0)

Só correções, nada novo (delta sobre a 2.13.1; servidor não mudou):

- **Membros** — a lista virou painel sobreposto permanente de 300px
  em qualquer largura (a classe do overlay vinha fixa no HTML e
  vencia o "oculto"), cobrindo chat, palco, compositor e o próprio
  botão Membros. Agora: coluna normal acima de 1100px; sobreposto
  só até 1100px, com véu, botão ✕, Esc e clique fora — e o botão
  Membros sempre alcançável (o painel começa abaixo do cabeçalho).
- **Menu ⋯ do palco** — no celular qualidade/áudio da tela sumiam
  dentro do menu (a regra que esconde os rótulos na barra alcançava
  o menu, que morava dentro dela), Configurações virava um círculo
  cortado com o texto vazando e o menu esticava vazio até 62dvh;
  no desktop o botão Configurações sumia preso no menu oculto.
  Menu fora da barra, altura pelo conteúdo, Configurações como
  linha no menu do celular e círculo na fileira do desktop.
- **Menu da pessoa** — o botão ⋯ da pílula estava sem estilo
  (classe do JS diferente da do CSS) e o menu esticava alto e
  vazio; estilo correto e altura pelo conteúdo, dentro da tela.
- **Cabeçalho do YouTube juntos** — estourava em 360/390px e
  focar/tela cheia/pular/parar/fechar saíam da tela. Título
  encolhe, o texto "Meu volume" some no estreito (o slider fica)
  e os botões compactam; vale também p/ palco estreito no desktop.
- **Contraste** — nos temas degradê escuros a caixa de mensagem,
  a busca, o soundboard e os chips ficaram claros demais sobre o
  trecho vivo do degradê (texto claro sumia); superfície escura de
  verdade. Nome do dono marrom sobre a pílula do quadro (sempre
  escura) em tema claro vira dourado legível.
- **YouTube sem vídeo** — com transmissão no palco e nenhum vídeo
  tocando, o YouTube dividia a tela com uma área vazia gigante.
  Agora recolhe compacto (cabeçalho + campo + botões, fila curta
  se houver) e a transmissão fica com a altura toda; tocando, a
  divisão é a de sempre. Sincronização, volume individual e o
  fechar local ✕ não mudam.
- **Sliders** — a bolinha do "Meu volume" sumia cortada no máximo;
  respiro lateral em todos os sliders (pessoa, transmissão,
  configurações, microfone etc.).

### 🩹 Correções pós-auditoria — pacote 2 (2.15.0)

Só correções, nada novo (delta sobre a 2.14.0):

- **Regras** — editar o texto derrubava a turma da voz (a versão
  subia sozinha e quem ficou pendente era tirado da sala, com
  chamada DM órfã). Agora editar o texto **não** pede aceite novo;
  só marcar "pedir aceite de novo" ou religar as regras pede — e
  quem está na voz/chamada continua lá, avisado, aceitando ao sair.
- **Entrada na voz recusada** — regras, rate-limit, lotação e
  permissão viravam "voz fantasma" (palco aberto, servidor sem ver
  a pessoa na sala): só "sala cheia/privada" desfaziam a entrada
  otimista. Toda recusa agora responde com código, desfaz a
  entrada, volta p/ sala anterior e avisa claro; sem confirmação
  em 6s, desfaz também.
- **Chamada DM recusada** — ocupada/regras/castigo/expirada caíam
  no aviso genérico e a tela ficava presa em "Ligando…/
  Conectando…". Recusa encerra a fase na hora, e cada fase tem
  timeout local (35s tocando, 15s conectando) como rede de
  segurança.
- **Janela 761–900px** — o palco era esmagado p/ ~150px entre
  canais e chat. Nessa faixa palco e chat alternam (aba
  **Palco | Chat**, igual ao celular), canais encolhem um pouco e
  qualidade/áudio/configurações moram no menu ⋯. Acima de 900px,
  lado a lado como sempre.
- **Sobreposições** — o menu ⋯ do palco ganhava z-index 320 no
  código e flutuava sobre modal/admin/chamada; o tooltip era 300
  global; emoji/menu ficavam presos atrás da chamada; a gaveta
  não fechava membros/soundboard de verdade. Pilha única
  documentada no `style.css`, transitórios fecham quando uma
  camada maior abre, e menus respeitam a safe-area do aparelho.
- **ngrok** — o README indicava, mas a lista de hosts recusava o
  link (`ngrok-free.app`/`ngrok.app`/`ngrok.io`) no WebSocket,
  nos uploads e nos atalhos globais do aplicativo. Aceito com o
  host **exato** liberado (ver alternativa ngrok abaixo) e o app
  de PC procura o link atual se o ngrok salvo tiver morrido.
- **Trava de instância** — após um crash, PID reutilizado por
  outro programa recusava a subida sem orientar; e dois FST
  abrindo juntos podiam ler a trava vazia um do outro e subir os
  dois. Escrita atômica da trava, leitura paciente, remoção sem
  corrida — e a recusa agora orienta apagar o `data.json.lock`
  se nenhum FST estiver aberto.

### 🩹 Correções pós-auditoria — pacote 3 (2.16.0)

Só correções, nada novo (delta sobre a 2.15.0):

- **Service worker** — o prazo de 30s cortava o download de anexo
  de 10 MB por túnel lento e a abertura lenta caía na tela de
  "fora do ar" aos 15s. O prazo agora vale só até os cabeçalhos
  (anexo 120s, navegação 45s); o corpo baixa sem corte, e o fetch
  reconstruído preserva mode/redirect/referrer/credentials.
- **Fila de envio cheia** — evento crítico (mensagem, presença,
  YouTube, sinalização) que não cabia na fila sumia em silêncio e
  a tela divergia do servidor para sempre. Agora a sessão fecha e
  o cliente reconecta e ressincroniza pelo welcome; só descartável
  (digitando, prévia, pong, soundboard) cai. O fechamento
  interrompe até envio bloqueado no TCP, e o `send_direct` virou
  síncrono e na ordem (sem spawn trocando respostas de lugar).
- **Texto recusado não some** — mensagem barrada pelo rate-limit,
  canal apagado ou que virou privado no meio da composição, texto
  acima do limite e DM inválida devolviam silêncio e a caixa já
  estava limpa. Toda recusa devolve o texto (restore) com aviso;
  canal morto volta para a caixa atual em vez de rascunho de um
  destino que não existe mais, e compondo num canal que some o
  texto vem junto para o novo destino.
- **Mensagem na janela do welcome** — quem entrava/reconectava
  perdia a mensagem ao vivo que chegava enquanto o snapshot era
  montado (não estava no snapshot e a difusão pulava quem ainda
  não tinha nome na presença). O destinatário é registrado antes
  do snapshot, os eventos da janela esperam numa fila e saem logo
  depois do welcome, na ordem.
- **Tooltips** — anexar/emoji/enviar abriam para baixo, fora da
  tela; a classe de supressão (toque/rolagem) não tinha CSS; a
  área de toque de 44px usava o mesmo `::after` do tooltip e
  apagava o texto em aparelho toque+mouse; botão no fim de lista
  rolável cortava. Tooltip do compositor abre para cima, supressão
  funciona, área de 44px virou `::before` e o posicionamento
  considera o fundo da lista.
- **Modais** — a regra genérica `.modal` vencia as variantes:
  perfil com moldura de 28px em volta do banner, regras e
  diagnóstico encolhidos, "Atender com câmera" cortado com
  reticências. Variantes com largura/padding próprios e botões da
  chamada quebrando em linhas sem cortar texto.
- **Sidebar/palco/chat estreito** — avatar do ocupante esticava
  (o `flex:1` pegava o invólucro do avatar) e o aviso ICE
  estourava; quadro "quer assistir" baixo (faixa de 108px) cortava
  o botão atrás da pílula e o aviso ICE sobrepunha a pílula;
  "Solte para enviar" cobria o chat inteiro (virou faixa acima do
  compositor); textarea sem `min-width:0` e apelido+cargo+hora
  empurravam o ⋯ gerando rolagem horizontal em chat estreito.

---

### 🩹 Correções pós-auditoria — pacote 5 FINAL (2.18.0)

Só correções, nada novo (delta sobre a 2.17.0, itens 33–45):

- **Prévia de link** — segunda mensagem com a mesma URL durante a
  busca (ou busca acima do teto simultâneo) ficava sem cartão para
  sempre. Agora espera a busca terminar e usa o cache; sem vaga de
  concorrência, retenta por até 30s em vez de descartar.
- **Teclado/modais/gaveta** — a trava de Tab seguia a ordem do DOM,
  não o modal do topo: chamada sobre as regras era inalcançável pelo
  teclado. Agora manda o z-index, o foco inicial/retorno respeita o
  topo, e a gaveta fechada no celular sai do Tab e do leitor de tela
  (inert + visibility), sem foco preso em canal invisível.
- **Limites só contam sucesso** — 5 criações de canal falhas
  bloqueavam por 1h e upload inválido consumia vaga do teto/minuto;
  agora só o que deu certo conta (a vaga do upload é devolvida na
  falha). Argon2 conferia até 3× no mesmo upload: uma vez só. O
  socket da tela de entrada fechava em 30s no meio do preenchimento:
  prazo de 10 min (teto de não-autenticados continua).
- **Atalho global ocupado** — trocar para uma tecla ocupada por outro
  programa desregistrava também o atalho antigo e a função ficava
  sem nenhum. Agora o antigo continua valendo (a configuração que
  fica gravada é a efetiva) e o aviso diz qual foi mantido; código
  que não vira atalho global idem. Limpar o atalho continua limpando.
- **Trava de dados** — serializar o `data.json` inteiro e migrar hash
  antigo (Argon2) seguravam a trava e atrasavam a rajada de
  mensagens. Clone sob a trava e JSON fora; hash calculado fora e
  trocado só se ainda for o que foi conferido.
- **Primeiro código pessoal** — aparelho legado sem relógio
  (`first_seen_at=0`) empatava com os outros e um arbitrário podia
  definir o primeiro código do apelido. Ambíguo agora só com
  liberação do dono; aparelho único ou mais antigo inequívoco segue
  podendo.
- **Canal apagado** — os eventos `channel_deleted`/`bans_list` eram
  mortos (o servidor manda a lista filtrada) e a limpeza nunca
  rodava: rascunho órfão ressuscitava se o id fosse reusado (sala
  AFK recriada). Limpeza no diff da lista nova e cases mortos fora.
- **Qualidade de tela** — valor salvo inválido virava select em
  branco e toast de "alterada" sem alterar (fallback silencioso).
  Normaliza para 720p30 e o toast só diz "alterada" se aplicou.
- **Classes/código mortos** — `.hint` do diagnóstico e `.occ-name`
  ganharam CSS de verdade (o ponto de qualidade não estica mais);
  marcadores sem CSS/leitor e funções mortas
  (`blurComposerOnMobile`, `addScreenTracksToPeer`, lookup do
  `#settings-close`) removidos.
- **Configurações** — a flag da navegação era marcada antes de
  montar: se a primeira abertura falhasse, nunca montava sem
  recarregar. Flag só depois de montar; falha restaura a lista
  simples e a próxima abertura tenta de novo.
- **Miudezas** — convite revogado limpa o código salvo no aparelho;
  a cota de uploads contava o arquivo duas vezes por um instante
  (reserva + contador) e recusava perto do limite; digitando no
  chat da sala de voz não exige mais permissão de falar na voz.

### 🩹 Correção urgente (2.18.1)

Só correções, nada novo (cumulativo sobre a 2.13.1, incluindo os
pacotes 2.14.0–2.18.0):

- **Sinalização da voz** — cada signal WebRTC lançava um erro no
  cliente (`handleSignal` síncrona com `.catch` no chamador) e
  forçava reconexão à toa. Agora sempre devolve Promise e a fila
  por peer processa na ordem.
- **Push no celular** — o curl do push tinha o separador `--`
  antes dos cabeçalhos: o curl tratava cabeçalho e endereço como
  URLs e a notificação nunca saía. Cabeçalhos antes, `--` só antes
  do endereço, e descarte em `NUL` no Windows.
- **Senhas iguais recusadas** — senha de dono igual à de entrada
  anula a proteção (quem sabe entrar sabe a de dono). O servidor
  não sobe com as duas iguais e o painel recusa a troca que
  igualaria as duas, com explicação na tela/janela.
- **Testes de integração no Windows** — arquivos em pasta
  temporária única do sistema (nada de `/tmp` fixo herdando
  `data.json`/trava velhos), prazos generosos esperando a condição
  acontecer, processo encerrado e esperado sair (trava apagada)
  antes de reusar porta/arquivo, e o teste de limite de pedidos em
  levas até barrar, sem depender de relógio curto.

---

### 🛡️ Correções de servidor (Etapa C, sobre a 2.18.1)

Só correções, nada novo de tela:

- **Cargo com permissão exige código pessoal** — antes, quem soubesse
  o apelido de um moderador entrava com as permissões dele. Agora
  apelido com cargo que tem permissão (ou que está numa lista de
  canal privado/falar/anexar/tela) só ganha o privilégio depois de
  definir um **código pessoal** (Configurações → Meu perfil). Quem já
  tinha cargo continua entrando e conversando normalmente; as
  permissões ficam suspensas até definir o código. O primeiro código
  segue a regra de sempre: aparelho mais antigo do apelido, ou o dono
  libera em Pessoas → Liberar código. Cargo só de cor/nome não exige
  código, e o dono não precisa (ele já prova a senha de dono). Ao
  atribuir cargo com permissão a quem não tem código, o painel avisa.
- **Senhas/códigos não travam o servidor** — a conferência pesada
  (Argon2id) roda fora das threads principais, no máximo 2 por vez e
  300 por minuto no servidor inteiro (reconectar não zera). Se estiver
  ocupado, a resposta é "tente de novo", nunca "senha errada".
- **`data.json` nunca é sobrescrito no escuro** — arquivo ilegível ou
  com campo incompatível: o original é preservado como
  `data.json.corrompido-<data>`, o que dá para aproveitar é
  aproveitado campo a campo, e se não der para preservar, o servidor
  **não sobe** (em vez de começar vazio por cima). Estados estranhos
  de arquivo antigo (canal de tipo desconhecido, IDs duplicados,
  datas absurdas, cargos mortos) são normalizados na subida.
- **Tetos em tempo real** — no máximo 64 pedidos HTTP simultâneos com
  prazo (30s; upload 120s), corpo lento/longo é recusado sem drenar
  sem fim, anexo é servido em pedaços (não lido inteiro na memória),
  mapas internos são podados a cada minuto (apelido inventado não
  infla nada para sempre) e o `welcome` manda só os perfis de quem
  importa agora. Boas-vindas automática não expulsa mensagem de
  verdade de canal cheio.
- **Trava de instância e salvamento** — se não der para travar, o
  servidor não sobe (nada de duas instâncias no mesmo `data.json`);
  salvar roda fora das threads principais, com arquivo temporário
  único e permissão restrita desde a criação (Unix `0600`; no Windows
  o `icacls` roda a cada salvamento, não só na subida).
- **Código pessoal** — remover código que não existe é no-op (não
  derruba sessões), e troca simultânea em outro aparelho não é
  sobrescrita em silêncio.
- **Sala AFK nunca é privada**, em qualquer ordem de configuração.
- **Painel do moderador estreitado por permissão** — sem
  expulsar/castigar/mover, só vê quem está online; banidos só para
  quem expulsa; quem-tem-qual-cargo e categorias só para dono/
  gerenciar canais; registro só das próprias ações; versão/tempo de
  servidor só do dono. DM com participantes duplicados/malformados
  não abre para ninguém.
- **Flood dentro da sala** — sinalização WebRTC tem teto por alvo
  (240 sinais / 4 MiB por janela; excesso é descartado, nunca fecha a
  sessão de quem recebe) e a prévia de tela tem teto por sala.
- **YouTube juntos** — título busca no máximo 2 por vez, com cache de
  24h por vídeo; timestamp tem teto de 24h; `/shorts/` etc. só valem
  em host do YouTube de verdade.
- **Regras pendentes/castigo valem igual** para editar, reagir, fixar,
  YouTube juntos e criar canal (antes a cobertura era inconsistente).
- **Aparelho e upload** — segredo de aparelho evictado pelo teto vira
  lápide: não reivindica a identidade de novo; upload sem `user_id`
  válido é recusado (sem identidade previsível de reserva).
- **Banimento/expulsão/castigo casam também pelo aparelho** — trocar
  só o apelido no mesmo aparelho não foge. E quem prova o segredo do
  aparelho conhecido não fica trancado pelo bloqueio de tentativas
  que um atacante no mesmo IP provocou (o código continua sendo
  conferido). Limite honesto continua: aparelho + apelido novos estão
  fora do alcance — identidade aqui é apelido/conveniência, não conta.
- **Push** — inscrição com strings infladas é recusada antes de
  decodificar; endpoint já inscrito para outro apelido só muda de
  dono com as mesmas chaves (mesmo aparelho).
- **Cargos de canal** — listas sem duplicados e com teto; apagar um
  cargo limpa o ID morto de todos os canais.
- **Limpeza de órfãos segura** — `disk_name` adulterado
  (`../../data.json`) nunca vira remoção fora de `uploads/`; o
  contador de cota reconcilia com a pasta; trocar/remover
  avatar/banner/ícone apaga o arquivo antigo na hora.
- **Prévia de link** — imagem (`og:image`) só HTTPS e com host público
  conferido na busca, com prazo de DNS (3s). Limite honesto: sem
  proxy de imagem, o navegador resolve o nome de novo ao carregar;
  HTTPS + conferência reduzem, não eliminam, DNS que muda depois.
- **Automod** — contorno com separadores/repetição/leet
  (`p.a.l.a.v.r.a.o`, `palaaavrao`, `p4l4vr40`) não passa; link
  pelado (`discord.gg/...`, `exemplo.com`) conta; flood é por
  identidade (reconectar não zera); **moderador não é mais isento**
  de automod/flood (só o dono); DM bloqueada vai ao registro **sem o
  trecho** da mensagem.
- **Apelidos** — caracteres invisíveis/bidi são removidos, homóglifos
  (cirílico/grego/fullwidth) caem na mesma identidade do apelido
  real, e forma decomposta (NFD) é a mesma pessoa que a composta
  (NFC). Reação só aceita emoji de verdade (texto qualquer não).
- **Configuração inválida não sobe em silêncio** — porta/bind/LAN/
  senhas vazias/TURN pela metade/`FST_TRUST_PROXY` fora de `0|1`
  param a subida com explicação. Versões do workspace alinhadas em
  2.18.1 (a publicação continua gravando a nova versão).
- **Cabeçalhos** — CSP sem `unsafe-inline` em script (o script de tema
  entra por hash), imagem externa só HTTPS, `/api/health` só diz
  `ok`, e HSTS só atrás de proxy HTTPS (`FST_TRUST_PROXY=1` com
  `x-forwarded-proto: https`) — nunca em localhost/LAN HTTP.
- **Upload estrutural** — além dos magic bytes: PNG com CRC e fim
  exato, JPEG com dimensões e fim exato, GIF/WebP/PDF/ZIP/MP4
  conferidos, HTML/script colado (polyglot) recusado, imagem com
  dimensão absurda (acima de 16.384 px ou 50 MP; avatar 4.096 px)
  recusada.

---


### 🩹 Tudo arrumado (2.19.0)

Só correções, nada novo. Pacote **único e cumulativo sobre a
2.13.1**: junta os pacotes 2.14.0–2.18.0, a correção urgente
2.18.1 e a auditoria geral seguinte (itens 4–83), feita em etapas
— A: layout/design do cliente; B: comportamento do cliente;
C: servidor (detalhada na seção acima); D: app de PC, scripts e
infra; E: caça final a irmãos/regressões e este pacote.

- **Etapa A (layout)** — palco não esmaga mais entre 901–1600px:
  as colunas encolhem em degraus e a **lista de membros vira
  painel sobreposto até 1400px** (acima disso volta a ser coluna).
  No celular os controles da voz cabem sem empurrar o microfone e
  o **Sair vira só o ícone** (o rótulo continua no leitor de tela).
  Cor de cargo e selos com contraste ≥ 4,5:1 nos dois temas,
  alvos de toque de 44px, lightbox com foco/legenda/safe-area,
  "digitando" resumido sem vazar, textos longos sem estourar
  painéis, acessibilidade (aria-label, dialog, abas, toast
  anunciado), safe-area em paisagem e teto de largura em telas
  muito largas.
- **Etapa B (comportamento)** — trocar de sala mantém a live e
  sala AFK barra transmissão; recusa de entrada velha não desfaz
  entrada nova; cancelar e religar chamada DM não mistura as
  tentativas; configurações salvas corrompidas normalizam campo a
  campo; indicador de "falando" não prende nem vaza analisador;
  cargo com `-`, `.` ou `+` é mencionado; bio/atividade meio
  digitadas não publicam; qualidade de tela mostra a efetiva, sem
  fingir; **sem `prompt()` nativo** (modal próprio; o `confirm()`
  nativo continua nos pontos de sempre — limite conhecido);
  YouTube juntos não acumula script nem player velho; anexo sem
  tipo, rascunho, colar e lightbox robustos; filas de áudio/
  sinalização com teto e poda.
- **Etapa D (app/scripts/infra)** — comandos que a página manda
  ao app de PC só valem se a página for o **servidor salvo**, com
  limite de ritmo; link de túnel salvo que morreu (inclusive
  ngrok) volta a procurar o link atual; fechar sem bandeja encerra
  de verdade e "Abrir" recria a janela; link externo abre no
  navegador do sistema sem sequestrar o app, download de anexo/
  backup vai para a pasta de downloads com nome seguro; scripts
  de ligação/publicação com travas (PID exato, senha oculta sem
  sorteio fraco, versão sempre crescente, arquivo perigoso barra
  antes do commit); nuvem/Docker com imagens pinadas, healthcheck
  e limites; CI testa em todo push/PR só com leitura e só a
  release tem escrita, com tag conferida contra a versão dos
  arquivos. **Host de túnel só entra se for o exato configurado**
  (`FST_ALLOWED_HOSTS`) — sufixo de túnel não configurado não
  entra, mesmo parecendo legítimo.
- **Mudanças de comportamento para avisar a turma** — membros
  sobreposto até 1400px; Sair só ícone no celular; **cargo com
  permissão sem código pessoal perde as permissões** até definir o
  código (continua entrando e conversando); **moderador não é
  mais isento do automod/flood** (só o dono); upload com
  HTML/script colado (polyglot) é recusado; **variável de
  ambiente inválida impede o servidor de subir**, com explicação
  na janela, em vez de subir torto em silêncio; host de túnel só
  o exato configurado.
- **Etapa E (fechamento)** — a janela principal do app nasce em
  código (handlers de download/navegação), então o
  `tauri.conf.json` **não vai no pacote**: o seu já tem a chave do
  updater e o endereço preenchidos, e sobrescrever quebraria a
  atualização automática. Quem migra o seu arquivo é o
  `PUBLICAR-ATUALIZACAO.bat` (e o `COMPILAR-APP.bat`): troca só o
  bloco `"windows"` por `"windows": []`, preservando chave e
  endereço byte a byte, e confere o resultado antes de enviar.
  Se o app abrir com um conf antigo ainda não migrado, ele reusa
  a janela declarada em vez de falhar na abertura (sem os
  handlers novos naquela abertura; publicar/compilar de novo
  resolve). Versões alinhadas em 2.19.0 em todos os arquivos,
  incluindo os `Cargo.lock` e o `package-lock.json` (que o
  publicar agora também atualiza).

---

### 🩹 Auditoria pós-2.19.2 — tudo arrumado (2.20.0)

Só correções, nada novo. Pacote **único e cumulativo sobre a
2.19.3**: os 87 itens da auditoria feita depois da 2.19.2, em
três etapas — servidor; cliente web; app de PC, scripts e infra.
O `tauri.conf.json` continua **fora do pacote** (o seu tem a chave
do updater): quem migra o seu arquivo é o publicar/compilar, que
agora também deixa **um instalador só (NSIS)**.

- **Servidor (itens 1–3, 17–28, 69–82)** — ban/kick/revogar
  convite derruba também quem ainda está no meio do login, e
  trocar a senha invalida login de dono/entrada começado antes;
  **castigo barra de verdade** voz, upload, sinalização, perfil,
  YouTube juntos, digitando e apagar (o dono continua isento), inclusive
  trocando só o apelido no mesmo aparelho; **modo lento é
  permissão de gerenciar canais**, não castigo — quem só pode
  castigar não muda mais o modo lento; campo vazio de
  senha/código não conta como tentativa errada; anexo de
  mensagem podada morre junto (sem órfão no disco nem no
  contador); salvamento serializado com geração (save velho
  nunca sobrescreve o novo) e mensagem inválida no `data.json`
  não derruba o canal inteiro; filas e presença com teto em
  bytes e coalescência; download/upload/backup fora das threads
  principais com prazo total; prévia de link só para IP público
  de verdade (allowlist IPv6, NAT64/6to4/documentação fora) com
  teto de tarefas; push com teto global de envios; mover para
  AFK ou entrar em outra sala encerra a chamada DM; invisível
  aparece offline também para moderador e fora dos contadores;
  e os limites finos (teto de reação por emoji, retry do título
  do YouTube, vaga prioritária de senha para o dono, Host
  conferido mesmo sem Origin, regras pendentes acompanhando a
  sessão, upload só do mesmo aparelho, subida que não grava não
  sobe em silêncio).
- **Cliente web (itens 16, 29–35, 55–68)** — permissão de
  microfone/câmera que falha, rejeita ou já vem negada não trava
  a tela; foco volta ao compositor depois do upload (sem roubar
  de modal aberto); tela cheia com plano B (Safari antigo
  inclusive — **login em Safari antigo voltou a funcionar**);
  memória do chat com teto e janela de mensagens limitada sem
  perder a mensagem citada; navegação por teclado (roving) em
  reação/citação/anexo; estatísticas de conexão um ciclo por
  vez; anexo que falhou reenvia sozinho quando é seguro e pede
  confirmação quando não é; editar para vazio avisa em vez de
  cancelar em silêncio; toast pausa em aba oculta; indicador de
  falando sem vazar analisador; textos e rótulos corrigidos
  (mouse só no apertar-para-falar); `accept` do upload igual à
  validação do servidor; arrastar arquivo para a conversa
  inteira, com modal bloqueando; Esc cancela edição/resposta de
  qualquer foco; offline sem imagem externa; CSS com plano B
  (`vh` antes de `dvh`, `color-mix`, `:has`); acessibilidade
  (`aria-controls`/`labelledby`/`describedby` resolvendo).
- **App de PC, scripts e infra (itens 4–15, 36–54, 83–87)** —
  placeholder ou chave vazia do updater **não chega à
  publicação** e o preparar valida o que gravou; página só manda
  comando ao app se for o servidor salvo, com capability enxuta
  na tela local; publicação só leva arquivo da **allowlist**,
  com varredura de conteúdo suspeito (chave privada/senha
  literal barra antes do commit, sem `git add -A`); link do
  túnel isolado, com vigia e **limpeza ao fechar**; cloudflared
  conferido por hash a cada uso; CI testa em todo push/PR só
  com leitura, tag estrita conferida contra a versão dos
  arquivos, release nasce rascunho e só vira "latest" completa,
  segredo de assinatura isolado; senha de dono diferente da do
  servidor, **senha gerada mais forte** e porta conferida antes
  de subir; tela local do app com timeout que cobre o corpo,
  salvar sem reverter o que a página sincronizou (nem edição
  feita durante o salvar) e conectar manual que falha retoma a
  busca automática sem salvar endereço morto; `.bat`/`.ps1` com
  CRLF garantido no checkout; publicar retoma de onde parou
  (commit/tag/push parcial) e o reparo do `tauri.conf.json`
  confere a estrutura e grava com fsync; nuvem com HTTPS
  externo, coturn e Caddy revisados; **instalador só NSIS**
  (quem tinha o MSI desinstala uma vez — ver `desktop/README.md`),
  toolchain do Rust e Node pinadas (`rust-toolchain.toml`,
  `.nvmrc`) e `npm ci` no lugar de install solto.

**Mudanças de comportamento para avisar a turma** — modo lento
agora exige permissão de gerenciar canais; castigo vale também
na voz, no upload e no YouTube juntos; instalador do app só
NSIS (MSI antigo: desinstalar uma vez); senha gerada pelos
scripts mais forte; link do túnel é limpo ao fechar o servidor;
login em Safari antigo voltou.

---

### 🩹 Auditoria pós-2.20.0 — tudo arrumado (2.21.0)

Só correções, nada novo. Pacote **único e cumulativo sobre a
2.20.0**: os 81 itens da auditoria feita depois da 2.20.0, em
três frentes — servidor; cliente web; app de PC, scripts e
infra — mais o lint de shell antigo. O `tauri.conf.json`
continua **fora do pacote** (o seu tem a chave do updater e o
endereço preenchidos; o da árvore de desenvolvimento é só
placeholder e sobrescrever quebraria a atualização
automática). Entram o `Cargo.toml`/`Cargo.lock` novos: o
servidor passou a aceitar conexão com prazo de headers e teto
de conexões (dependências `hyper`/`hyper-util`/`tower`, nas
mesmas versões que o axum já trazia).

- **Servidor (itens 6–11, 20–26, 66–77)** — variar o apelido
  não contorna mais o limite de tentativas da senha do
  servidor/dono (balde por IP+escopo; código pessoal segue por
  apelido+IP); permissões exibidas respeitam o código pessoal
  suspenso; apelido inventado com foto/banner não escapa da
  poda de perfis e foto/banner só de identidade conhecida;
  upload reserva cota e memória **antes** de ler o corpo e
  ajusta ao tamanho real (commit sem contar duas vezes);
  push de menção com teto de alvos por mensagem e prioridade;
  revogar convite/castigar/derrubar sessão conferido sob a
  mesma trava, derrubando toda sessão do apelido (castigo vale
  pelo apelido, trocar só o nome não foge); moderador não move
  nem expulsa quem está em sala privada que ele não vê;
  sinalização de voz/vídeo não é descartável em bloco (só o
  que se repete cai); aceite das regras só vale para a versão
  que a pessoa viu; texto guardado cortado no teto e coleções
  normalizadas (dado adulterado não infla o welcome); automod
  em tempo ~linear, sem falso positivo em palavra maior;
  download com Range, headers com prazo (slowloris) e teto de
  conexões TCP no accept.
- **Cliente web (itens 1, 12–19, 54–65)** — **texto legível em
  todos os temas** (cargo, texto secundário e cores semânticas
  com contraste ≥ 4,5:1, inclusive degradê/claro/escuro;
  inicial do avatar sem foto idem); tema salvo inválido vira
  Ônix em vez de quebrar; Esc age só na camada visual do topo
  e chamada/regras consomem sem roubar o foco (anunciam por
  leitor de tela); trava de Tab em lightbox/menu/emoji/painéis;
  linhas de mensagem sem interativo aninhado, com roving;
  spoiler escondido do leitor de tela até revelar e teto de
  aninhamento de formatação; cabeçalho/palco fluidos na faixa
  901–950px e `forced-colors`; busca de DM só aceita a
  pendência atual; tablist/autocomplete completos por teclado
  (setas/Home/End, combobox); aria-live sem repetição; pílula
  de rolagem fora do Tab quando escondida; painel admin
  preserva foco/select/rolagem no snapshot; upload de
  avatar/banner só da tentativa mais recente; detecção de
  falando econômica (stride + ducking) e grade de emoji com as
  colunas reais.
- **App de PC, scripts e infra (itens 2–5, 27–53, 78–81)** —
  **atualização não corta mais a call**: baixa durante a voz e
  só instala ao sair; guardas de publicação varrem **cada
  commit local** não publicado (segredo em commit local barra
  antes do push, não só o que está staged); link do túnel nos
  scripts `.sh` (Linux/macOS) gravado certo, com vigia
  conferindo PID+criação e o conteúdo exato; **primeira
  abertura sem servidor salvo procura o link atual publicado**
  em vez de cair em localhost; extensão perigosa normalizada
  contra contornos e `data:`/`blob:`/`about:` restritos, com
  `tauri.localhost` estrito; workflow de release sem corrida
  entre tag e retomada manual e sem rebaixar o latest;
  porta sem octal/overflow em `.bat` e `.sh`; coturn sem
  CLI/TLS expostos, admin do Caddy só local e health na porta
  certa; compilar confere Node/placeholder antes; e o lint de
  shell (`shellcheck -S warning`) limpo nos três `.sh`.

**Mudanças de comportamento para avisar a turma** — a
atualização do app baixa em segundo plano e instala ao sair
da voz (não corta a call); quem abrir o app pela primeira vez
sem servidor salvo é levado ao link atual sozinho; errar a
senha do servidor muitas vezes trava por IP mesmo trocando o
apelido; texto dos temas degradê/claro ficou legível.

---

## ⚠️ Limites honestos (importante)

1. **Microfone/câmera/tela exigem `localhost` ou HTTPS.** É regra do
   navegador, não do FST. Para você (`localhost`) funciona sempre. Para os
   amigos, o link precisa ser **HTTPS** — por isso o túnel abaixo. Pelo IP da
   rede local (`http://192.168...`) o chat abre, mas o navegador tende a
   bloquear microfone/câmera/tela.
2. **Malha P2P com ~10 pessoas:** voz com 10 é tranquilo. Mas cada tela ou
   câmera transmitida é enviada **uma cópia para cada espectador** — quem
   transmite gasta upload × número de espectadores. Exemplo: tela 720p30
   (~2,5 Mbps) para 9 pessoas ≈ 22 Mbps de upload. Recomendação: **1–2 telas
   por vez**, qualidade conforme o upload de quem transmite (480p/720p30
   resolve quase tudo; 1080p60 é para upload alto e pouca gente).
3. **Apertar para falar no navegador não é global.** A tecla/botão do mouse
   só funciona com a janela/aba do FST em foco e o cursor sobre a página;
   com o jogo em foco não chega. Para PTT **global** (jogo em foco), use o
   **aplicativo de PC** da pasta `desktop/` (atalhos globais de teclado
   e botão do mouse no apertar-para-falar — ver `desktop/README.md`;
   mutar/ensurdecer globais são de teclado). Com o cursor sobre o vídeo do YouTube, o clique vai
   para o player (iframe) e pode não chegar ao PTT: tire o cursor de cima
   do vídeo para falar. Dica: deixe o FST num segundo monitor ou use
   atividade de voz jogando.
4. **Redes muito restritas** (NAT simétrico, Wi-Fi de empresa/faculdade)
   podem impedir a conexão direta de voz entre duas pessoas. A solução é um
   servidor **TURN** (configuração abaixo). Para uso em casa, o STUN público
   já incluso costuma bastar.
5. Não é um serviço público: quem tem o link entra (proteja com senha, abaixo).
   O histórico fica no `data.json` na pasta do programa — faça backup dele se
   quiser guardar as conversas.
6. **A busca cobre o histórico guardado do canal** (as últimas 500
   mensagens por canal, que é o que o servidor guarda e manda ao entrar).
   Mensagem mais antiga que isso não aparece na busca nem na tela.
7. **Sons e atalhos valem só com a aba do FST em foco** (igual ao apertar
   para falar). E os sons só começam depois do primeiro clique/tecla na
   página — é a regra de autoplay do navegador, não defeito.
8. A **bolinha de qualidade** é uma estimativa da sua conexão direta com
   cada pessoa (ping e perda medidos na malha P2P). Vermelho numa pessoa
   só costuma ser a internet dela ou a rota entre vocês, não o servidor.
9. **Identidade é o apelido, sem conta** — vale para perfil (foto/status),
   DM e dono: quem souber o apelido entra como aquela pessoa (e vê as DMs
   dela); quem souber a senha de dono vira dono. O que mudou na 2.6.0:
   editar/apagar/reagir como autor exige o **segredo do aparelho**
   (copiar o `user_id` público não basta) e código pessoal protege o
   apelido, e cargo com permissão só vale com código pessoal
   definido (Etapa C). Para um grupo de amigos com link privado +
   senha do servidor, é o equilíbrio certo; não é um sistema de
   contas: trocar aparelho + apelido continua fora do alcance de
   banimento/castigo.
10. **Anexos ocupam disco** na pasta `uploads/` (ao lado do `data.json`).
    Apagar a mensagem apaga o arquivo se ninguém mais referencia, e
    trocar/remover foto/banner/ícone apaga o antigo na hora (Etapa C);
    órfãos restantes saem na limpeza do painel. Backup completo
    = `data.json` + pasta `uploads/` juntos.
11. **Estéreo (voz e áudio da tela) é pedido, não garantido**: depende do
    microfone/fonte e do navegador dos dois lados. O bitrate, esse sim, é
    aplicado de verdade no envio.

---

## Amigos fora de casa: link HTTPS em 1 clique (recomendado)

### O jeito fácil: `INICIAR-COM-LINK.bat` / `./iniciar-com-link.sh`

1. **Windows:** clique duas vezes em **`INICIAR-COM-LINK.bat`**.
   **Linux/macOS:** rode `./iniciar-com-link.sh`.
2. Ele compila/sobe o servidor, abre um **túnel HTTPS da Cloudflare**
   (grátis, sem conta) e mostra na janela:

   ```
     MANDE PARA OS AMIGOS:

     Link:  https://palavra-palavra-palavra.trycloudflare.com
     Senha: gato-lobo-rio-estrela-cafe-ponte-1234
   ```

3. **Mande o link + a senha** para os amigos (WhatsApp, Discord, onde for).
   Eles só abrem o link no navegador, escolhem um apelido e digitam a
   senha — não instalam nada. Como é HTTPS, microfone/câmera/tela
   funcionam para todo mundo.
4. Para você, o navegador abre sozinho em `http://localhost:3000`.
5. **Deixe a janela aberta.** Para encerrar servidor e túnel juntos:
   **Ctrl+C** ou fechar a janela. Desligou, o link morre para todo mundo.

**Senha neste modo é obrigatória** (quem tem link + senha entra): se você
não definiu `FST_SENHA`, o script gera uma senha forte e legível
(6 palavras + número de 4 dígitos) só para aquela ligação e mostra
junto do link; se já definiu, usa a sua. Senha errada repetida gera
espera progressiva (até 60s) por apelido tentado, sem trancar os
amigos legítimos atrás do túnel. A senha
de **dono** (`FST_DONO_SENHA`, poderes de moderação 👑) é opcional e nunca
é gerada sozinha — o script oferece definir na hora, ou fixe com um atalho:

```bat
@echo off
set "FST_SENHA=minhasenha"
set "FST_DONO_SENHA=senhadodono"
call INICIAR-COM-LINK.bat
```

Senha com `!...!` ou `%...%` não grave no atalho: o `.bat` expandiria
esses trechos como variável. Deixe sem definir e digite na leitura
oculta que o script oferece (a de dono), ou use a senha gerada.

**Avisos honestos do modo link:**

- O **link muda a cada vez** que você ligar neste modo (túnel grátis sem
  conta), mas é publicado no GitHub (`link-atual.txt`) e o **app dos
  amigos detecta sozinho** ao abrir — sem colar link novo.
- **Quem tem link + senha entra.** Não poste o link em lugar público.
- O tráfego dos amigos **passa pela Cloudflare** até o seu PC (é assim que
  o túnel funciona) e o desempenho depende da sua internet — principalmente
  do seu **upload**, já que o servidor e as vozes/telas saem da sua casa.
- **Desligou o PC / fechou a janela, acabou** para todo mundo.
- Porta 3000 ocupada (outro FST aberto): o script avisa e não sobe outro.
  Feche o outro ou use `FST_PORT=3001`.
- Sem internet ou download falhou: o script avisa em português, o
  **servidor local continua no ar** em `http://localhost:3000` e a janela
  não fecha sozinha.

**Sobre o `cloudflared`:** o script usa uma **versão fixa (2026.12.2)**
baixada **somente** de `github.com/cloudflare/cloudflared` (página de
releases) para a pasta `ferramentas/`, e **confere o SHA-256** do
arquivo contra o valor fixado no script antes de rodar — se não
conferir, apaga e não roda o túnel. Nas próximas vezes reusa o arquivo
já conferido. Para atualizar a versão fixada, troque versão e hash
juntos nos scripts (instruções no topo de cada um) pelos valores da
release oficial em <https://github.com/cloudflare/cloudflared/releases>.

### Jeito manual (se preferir controlar na mão)

1. Baixe o `cloudflared` em
   <https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/>
   (Windows: arquivo `cloudflared-windows-amd64.exe`).
2. Com o FST rodando (`INICIAR.bat`), abra outro terminal na pasta do
   `cloudflared` e rode:

   ```
   cloudflared tunnel --url http://127.0.0.1:3000
   ```

3. Ele mostra um link tipo `https://algo-aleatorio.trycloudflare.com`.
   Passe esse link para os amigos (e defina `FST_SENHA` no servidor).
   Deixe os dois terminais abertos (FST + cloudflared).

### Alternativa: ngrok

1. Crie conta grátis em <https://ngrok.com> e instale o ngrok.
2. Com o FST rodando: `ngrok http 3000`
3. Passe o link `https://...ngrok-free.app` que ele mostrar e
   libere o host **exato** dele no servidor antes de ligar:
   `FST_ALLOWED_HOSTS=abc123.ngrok-free.app` (sem isso o
   WebSocket/upload recusa — sufixo de túnel qualquer não entra
   mais, para subdomínio de atacante não virar porta de entrada;
   o link do modo link/cloudflared entra sozinho pelo
   `link-atual.txt` publicado). No aplicativo de PC é só colar o
   link como servidor: os comandos do app só valem para a página
   do servidor salvo. Na primeira
   visita o ngrok grátis pode mostrar uma página dele antes do
   FST — é só clicar para continuar. Defina `FST_SENHA` no
   servidor, igual ao outro túnel.

---

## Aplicativo de PC (pasta `desktop/`)

Janela própria estilo Discord instalado, com **atalhos globais
de teclado e botão do mouse** (apertar para falar segurado, mutar,
ensurdecer — funcionam com o jogo em foco), bandeja do sistema,
início com o Windows opcional e **atualização automática** pelo
GitHub (adiável em voz: baixa durante a call, só instala ao sair).
Na primeira abertura, sem servidor salvo, ele **procura o link
atual publicado** e conecta sozinho. O app é distribuído pronto
(instalador NSIS); compilar é só para desenvolvimento — passo a
passo em [`desktop/README.md`](desktop/README.md).

---

## Configurações do servidor (variáveis de ambiente)

Nada é obrigatório. Para usar, defina antes de iniciar. No Windows, dá para
criar um arquivo `INICIAR-COM-SENHA.bat` assim:

```bat
@echo off
set "FST_SENHA=minhasenha"
set "FST_DONO_SENHA=senhadodono"
call INICIAR.bat
```

| Variável | Para que serve | Padrão |
|---|---|---|
| `FST_PORT` | Porta do servidor | `3000` |
| `FST_SENHA` | Senha exigida para entrar | sem senha |
| `FST_TURN_URL` | URL do servidor TURN (ex.: `turn:meu-turn.com:3478`) | — |
| `FST_TURN_USER` | Usuário fixo do TURN (legado) | — |
| `FST_TURN_PASS` | Senha fixa do TURN (legado) | — |
| `FST_TURN_SECRET` | Segredo HMAC do coturn: credencial TURN temporária por sessão (12h) | — |
| `FST_TRUST_PROXY` | `1` = confia no X-Forwarded-For do proxy (só com a porta fechada, kit nuvem) | desligado |
| `FST_TRUSTED_PROXY_IPS` | IPs/CIDRs que podem ser o proxy confiável (kit nuvem pina o IP fixo do Caddy, `172.31.240.3/32`) | qualquer IP privado/loopback |
| `FST_DATA_FILE` | Caminho do arquivo de histórico | `data.json` |
| `FST_DONO_SENHA` | Senha de dono (poderes de moderação 👑) | sem dono |
| `FST_UPLOADS_DIR` | Pasta dos anexos e fotos | `uploads/` ao lado do `data.json` |
| `FST_BIND` | Endereço de escuta (ex.: `127.0.0.1`) | `127.0.0.1` (só este PC) |
| `FST_LAN` | `1` = escuta na rede local toda (HTTP puro; o INICIAR liga e avisa) | desligado |
| `FST_ALLOWED_HOSTS` | Hosts **exatos** aceitos no Origin/Host (domínio próprio/túnel manual; sem curingas) | — |
| `FST_LINK_FILE` | Arquivo do link publicado cujo host exato é liberado | `link-atual.txt` |

Exemplo completo (Linux/macOS):
```bash
FST_SENHA=segredo FST_PORT=3000 ./iniciar.sh
```

**TURN grátis para testar:** serviços como o Metered (Open Relay) oferecem
credenciais TURN gratuitas com cadastro. Pegue URL/usuário/senha lá e coloque
nas variáveis acima — o FST entrega a configuração aos navegadores sozinho,
sem editar código.

---

## Problemas comuns

- **Antivírus acusou `build_script_build.exe` (ex.: Kaspersky
  `VHO:Trojan.Win32.Sdum.gen`)** — falso positivo clássico de compilação
  Rust: o zip não contém nenhum `.exe`; esse arquivo é gerado no seu PC
  pelo cargo ao compilar as dependências (axum/tokio/serde), é novo, sem
  assinatura digital e sem reputação, então a heurística estranha. Antes
  de confiar, confira no relatório do antivírus se o caminho completo está
  dentro da pasta do projeto (`...\fst-discord-v2\target\release\build\...\out\build_script_build.exe`).
  Estando lá: não adianta "desinfetar" (apaga o arquivo e a compilação
  quebra de novo); adicione a pasta do projeto às exclusões do antivírus
  (Kaspersky: Configurações → Ameaças e exclusões → Exclusões → adicionar
  a pasta `fst-discord-v2`), apague a pasta `target` se a compilação tiver
  quebrado e rode o `INICIAR.bat` de novo. Se o caminho for outro, fora da
  pasta do projeto, não exclua nada e investigue.
- **"Não consegui abrir a porta 3000"** — já tem um FST (ou outro programa)
  aberto. Feche o outro ou rode com `FST_PORT=3001`.
- **Amigo entrou mas não ouve/não fala** — quase sempre é o link sem HTTPS
  (veja o túnel) ou permissão de microfone negada no navegador (ícone de
  cadeado/câmera na barra de endereço → permitir).
- **Minha voz sai robótica/cortando** — diminua a qualidade da tela se estiver
  transmitindo, ou desligue a supressão de ruído nas configurações para testar.
- **Eco** — ligue o cancelamento de eco e, se possível, use fone.
- **O YouTube não toca para alguém** — a pessoa precisa ter clicado em algo na
  página uma vez (regra de autoplay do navegador); pedir para ela dar play
  uma vez resolve, e a sincronização puxa para a posição certa.
- **Quero zerar o histórico** — feche o servidor e apague o `data.json`
  (e a pasta `uploads/`, se quiser apagar anexos e fotos também).
  Na próxima abertura ele recria os canais padrão.
- **Arquivo recusado ao enviar** — confira o tipo (png/jpg/gif/webp, pdf,
  zip, txt, mp3, mp4) e o tamanho (10 MB; foto de perfil 1 MB depois do
  recorte). Arquivo renomeado para outra extensão também é recusado: o
  servidor confere o conteúdo, não só o nome.

---

## Para quem quer mexer no código

- `src/main.rs` — servidor inteiro (Axum + WebSocket): presença, chat com
  persistência atômica, sinalização WebRTC (só entre quem está no mesmo canal
  de voz, entregue só ao destinatário), estado autoritativo do YouTube,
  limites anti-spam/tamanho e testes unitários (`cargo test`)
- `web/index.html`, `web/style.css`, `web/app.js`, `web/logo.png` — interface
  (embutida no binário na compilação; depois de editar, recompile)
- `testes-integracao.mjs` — teste automatizado com clientes WebSocket e
  HTTP reais (chat, presença, sinalização, YouTube, senha, desconexão,
  responder, fixar, espectadores, upload válido/inválido/traversal, anexo
  persistido e servido, avatar/status/invisível, DM entre dois sem vazar
  para o terceiro, soundboard com cooldown, dono mutando/movendo/
  desconectando/apagando e não-dono recusado, reinício com tudo
  persistido e `data.json` antigo):
  `cargo build --release && node testes-integracao.mjs`
- `testes-logica.mjs` — harness da lógica pura do cliente (qualidade da
  conexão, conflito de atalhos, sons, busca, contador de espectadores,
  validação de upload, chave de DM, emoji/soundboard embutidos e o SDP
  estéreo), extraída do bloco marcado em `web/app.js`:
  `node testes-logica.mjs`

Estrutura do protocolo WebSocket: eventos JSON com campo `event`
(`hello` — com `dono_senha` opcional —, `message` — com `reply_to_id` e
`attachment_id` opcionais; conteúdo pode ser vazio se houver anexo —,
`typing`, `reaction` — emoji ou `"fst-logo"` —, `edit_message`,
`delete_message` — dono apaga qualquer uma —, `pin_message`/
`unpin_message`, `create_channel`, `voice_join/leave/state`,
`watch_state` — telas que estou assistindo —, `profile_update`
(status/atividade/avatar_clear), `dm_message`/`dm_typing`, `soundboard`,
`owner_login`, `owner_action` — server_mute/unmute, server_deafen/
undeafen, move, disconnect_voice, disconnect, kick, ban, unban,
reset_pin, delete_channel, rename_channel, create_channel,
admin_snapshot, announce, set_server_password, set_owner_password,
backup_token (tudo só para sessão de dono validada no servidor) —,
`signal`, `yt_play_now`, `yt_enqueue`, `yt_control`, `yt_skip`,
`yt_remove`, `yt_ended`, `yt_stop`, `ping/pong`). O cliente recebe
`welcome` (com `pins`, `profile`, `profiles`, `dms`, `is_owner`,
`dono_enabled`), `presence` (com `watching`, `avatar`, `status`,
`activity`, `is_owner`, `server_muted`, `server_deafened` por pessoa;
invisível mascarado para os outros), `message`,
`message_updated/deleted`, `pins_updated`, `channel_created/updated/
deleted`, `typing`, `dm_message`, `dm_typing`, `soundboard`,
`profile_updated`, `owner_ok`, `owner_notice`, `owner_bans`,
`owner_log`, `owner_pins`, `admin_snapshot` (só dono),
`admin_announcement`, `admin_backup_token` (só dono), `signal`,
`yt_state`. Backup: `POST /api/admin/backup` com o cabeçalho
`X-FST-Backup-Token` (uso único, gerado por sessão de dono) baixa a
cópia sem hashes.
Upload é HTTP com corpo bruto (sem multipart): `POST /api/upload` (anexo,
10 MB) e `POST /api/avatar` (foto, 1 MB), metadados nos cabeçalhos
`X-FST-Name`, `X-FST-User-Id`, `X-FST-Filename`, `X-FST-Senha` (valores
percent-encoded) e o `Content-Type` do arquivo; a resposta traz o `id`
para usar como `attachment_id`. `GET /uploads/<id>` entrega o arquivo
pelo registro (content-type certo, `nosniff`, download com nome
original). No `data.json`, campos novos opcionais: `profiles`
(apelido→foto/status/atividade), `dms` (par ordenado→conversa),
`uploads` (id→metadados) e `attachment` na mensagem. `data.json` antigo
e configurações antigas do navegador abrem sem migração.

---

### 🩹 Auditoria pós-2.22.0 — tudo arrumado + otimização (2.23.0)

Só correções e otimização, nada novo. Pacote **único e
cumulativo sobre a 2.22.3**: os 62 itens da auditoria feita
depois da 2.22.0. Cliente: presença coalescida por frame,
mensagem sem barra oculta nem listeners próprios (delegação),
voz sem recriar ocupantes, cache de formatação, logo menor.
Servidor: assets com gzip em cache (~1,24 MB → ~330 KB sem o
wasm), fila com reserva atômica, watchdog de zumbi, corpo
HTTP com teto/prazo, presença sem serializar sob trava.
App/scripts/infra: guardas de publicação varrem arquivo
ignorado/commit local, link confere repositório e não apaga
link novo, workflow com cache só nos testes e sem duplicar
suíte, assinatura sem npm, Docker/Caddy/compose otimizados.
O passo `compose up` continua fora do CI (2.22.3).

### 🩹 Auditorias pós-2.23.0 — correções (2.24.0 a 2.29.0)

Rodadas de auditoria só de correções, nada novo. **2.24.0**:
cliente (formato/prévia, notificação, upload, lazy-load,
service worker, contraste), servidor (flood, ETag, no-store)
e workflow (publicar só o link não dispara a suíte; segue sem
`compose up` no CI). **2.25.0**: preparar-GitHub
(symbolic-ref), shutdown gracioso, X-Forwarded-For/proxies
confiáveis, coturn (hash, sudo, nome do compose) e cache do
CI. **2.26.0**: settings/TDZ, acessibilidade/contraste,
markdown, `safeMediaUrl`, fingerprint de assets, publicador
(pushurls e conf seguro), compose com proxy pinado, desktop
(timeout, download, mouse) e lançadores (vigia/instalador).
**2.27.0–2.29.0**: rodadas seguintes da mesma auditoria
contínua (correções finas em cliente, servidor, desktop,
scripts e infra, sem recurso novo).

### 🩹 Auditoria pós-2.29.0 — desktop/scripts/infra (2.30.0)

Só correções. Link `.sh` não publica sem gravar o
`link-atual.txt` local (paridade com o `.ps1`); guarda do
`tauri.conf` no CI confere `withGlobalTauri`/CSP/
`assetProtocol`/capabilities (tag manual não contorna); URL
com credencial mascarada em tela/log; lançadores tratam
variável vazia herdada, `CARGO_TARGET_DIR` herdado e espaços
em `FST_BIND`/`FST_LAN` igual ao servidor; vigia de subida no
`INICIAR-COM-LINK.bat` (fechar a janela durante a subida não
deixa órfão nem link publicado); shim `__TAURI__` só no frame
principal. Desktop: download recusado na janela de
configurações, `data:` confere origem, mais extensões
perigosas barradas, locks envenenados recuperados, updater
com teto/progresso, log de panic, bandeja volta após o
Explorer reiniciar, posição física salva (DPI misto), Mouse 2
em voz não abre o menu do jogo, tela de configuração com
botões vivos mesmo se a leitura falhar. Publicador:
restauração atômica, ambiente Git herdado neutralizado,
arquivos obrigatórios na árvore final, `porcelain -z`,
autor/tagger na varredura e padrões novos de segredo
(Bearer/URL com senha/base64 quebrado). Scripts Windows:
PowerShell ausente é erro honesto, vigia conferido ao subir,
sufixo de log sem colisão, teto de log na sessão, PID pelo
listener certo, encerramento gracioso, heartbeat com PID,
executável movido não confunde o vigia, PREPARAR recusa
symlink da chave e confere o clipboard. Scripts `.sh`:
health exato, pré-checagem de porta, senha sem depender de
locale, symlink do script resolvido, domínio com espaço não
vira outro, `.env` lido igual ao Compose, hash de build com
symlink/modo, `rules.v4` sem seguir symlink e prova só-local
não grava sucesso. Compose/Caddy: faixas negadas do coturn
com Teredo/6to4/benchmarking/ORCHID, `init: true` e idle do
Caddy reconciliado com o ping do WebSocket. CI: `paths-ignore`
não vale mais p/ tag (pulo só-link/só-docs virou decisão do
job preparar, só main/PR), main testa se a execução da tag
falhar, bundle confere contrato página↔desktop, dispatch
validado cedo, Node do piso e shellcheck pinados. Sem
`compose up` no CI, como antes.

### 🩹 Auditoria pós-2.30.1 — infra/desktop/scripts

Só correções. Coturn: faixa do Teredo corrigida p/
`2001:0000::/32` (era `/16` e bloqueava relay p/ IPv6 público
de `2001::/16`); o CI agora também confere que IP público
**não** está negado. Instalador da nuvem: o
`TURN_EXTERNAL_IP` é reconferido a cada rodada e atualizado
no `.env` se o IP público mudou (com o `--external-ip`
conferido no container; IP não reconferido não conta como
sucesso), e os carimbos de config/build registram a config
**aplicada** — a prova de fora (STUN/HTTPS público/IP) segue
reconferida e avisada a cada rodada, sem recompilar/recriar
tudo atrás de hairpin. Lançadores: aviso de log >20 MB
alcançável de novo; `FST_LAN`/`FST_BIND` só com espaços
avisam e valem como não definidos (`.bat` e `.sh` iguais);
túnel que morre sem PID descoberto é detectado pelo health
do link e o link morto é limpo (supervisão do `.bat` e vigia;
com PID vivo, só avisa — pode estar reconectando).
`PREPARAR-GITHUB.bat` não cai mais na sub-rotina após o
`pause` final. CI: bundle NSIS não compila duas vezes por
release (em tag/dispatch quem compila é o job de release;
push/PR seguem com bundle de teste), mudança só de
`dependabot.yml` não roda a suíte inteira (YAML validado no
`preparar`; tag nunca pula), toolchain derivada do
`rust-toolchain.toml` (cache inclusive, Dockerfile conferido
contra ele) e imagem do shellcheck em fonte única listada na
revisão manual de pins. Publicador: guarda de segredo conhece
o token de túnel da Cloudflare (`eyJh…`, decodificando e
exigindo as chaves `a`/`t`/`s` — JWT/base64 comum não barra).
Desktop: teto de 512 MB do updater aborta o download
**durante** (total anunciado ou bytes baixados), não só
depois de baixar tudo p/ memória. Sem `compose up` no CI,
como antes.
