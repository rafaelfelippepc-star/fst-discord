# Novidades do FST

Texto mostrado no aviso de atualização do app (campo `notes` do
`latest.json`) e na página da release. Uma seção por versão, a mais
nova primeiro. Escreva em linguagem do usuário, sem detalhe interno:
o `PUBLICAR-VERSAO.mjs` exige a seção da versão antes de publicar e
confere que o `latest.json` leva exatamente este texto.

## v2.40.25

- Correção da ligação que fechava sozinha ao conferir
  o Tailscale ("-replace foi inesperado"): a busca do
  Tailscale saiu da linha que quebrava o lançador e,
  se algo falhar, a janela agora fica aberta mostrando
  o erro e o log, em vez de fechar sem dizer nada.

## v2.40.24

- Correção do endereço fixo: a ligação podia pular o
  Tailscale em silêncio e cair no link temporário.
  Agora ela procura o Tailscale em vários lugares,
  sempre diz o motivo se não usar, abre a página de
  habilitar o Funnel na primeira vez e nunca anuncia
  link que não confirmou por fora.

## v2.40.23

- Endereço fixo com Tailscale: se o Tailscale estiver
  instalado e logado no PC do servidor, a ligação usa
  o endereço fixo ts.net e não depende mais do link
  temporário que falhou. Sem Tailscale, tudo segue
  como antes, com os túneis reserva.

## v2.40.22

- Correção urgente: a 2.40.21 quebrava na tela
  "procurando o servidor" com erro interno e não
  conectava. Agora a conferência do servidor roda
  até o fim e o app conecta normalmente, inclusive
  no link reserva.

## v2.40.21

- Correção do link reserva: o app conferia o servidor
  baixando ícones pesados com prazo curto, e no túnel
  reserva (que é lento) a conferência estourava o prazo
  mesmo com o servidor no ar — o "Salvar e conectar"
  não conectava. Agora a conferência é leve e o prazo
  acompanha a lentidão do túnel reserva.

## v2.40.20

- Túnel reserva automático: se o link principal não
  confirmar por fora mesmo depois das tentativas, a ligação
  abre sozinha um túnel reserva gratuito e só anuncia o
  link que responder de verdade. O app também passa a
  reconhecer e conectar sozinho nesses links reserva.

## v2.40.19

- Correção do link que era gerado mas não funcionava fora
  (o túnel subia "saudável" e o endereço não resolvia):
  agora a ligação confere o link antes de anunciar e, se
  não confirmar, recria o túnel sozinha até 4 vezes, sem
  derrubar o servidor. Só anuncia/publica link confirmado
  (ou o último, com aviso, se nenhum confirmar).

## v2.40.18

- Correção do vigia do link que não subia com o aviso
  "arquivo já está sendo usado por outro processo": cada
  lançamento do vigia agora usa arquivos próprios e o vigia
  reconhece o servidor pela porta se o número dele não
  vier, em vez de achar que o servidor morreu.

## v2.40.17

- Correção do link que era gerado mas não confirmava por
  fora e não conectava no app, com o servidor local no ar:
  o túnel agora usa o caminho TCP (http2) em vez do UDP
  padrão, que operadora e antivírus costumam bloquear, e
  a conferência do link espera mais antes de desistir.

## v2.40.16

- Correção da ligação travada no passo 3 de 6 ("preparando
  vigia de subida"), que voltou mesmo depois da 2.40.15:
  agora esse passo tem prazo máximo de 20 segundos. Se o
  vigia não responder, a ligação segue sem ele em vez de
  ficar presa, e o vigia principal tenta de novo no fim.

## v2.40.15

- Correção da ligação travada no passo 3 de 6 ("preparando
  vigia de subida"): o vigia escondido segurava a janela de
  ligação esperando, mesmo já tendo subido. Agora ele sobe
  sem segurar a ligação, e a conferência da janela não
  depende mais do serviço que travava.

## v2.40.14

- Correção do vigia do link: ele morria na largada com erro
  de parâmetro (PaiPid) e não subia. Agora o lançamento
  confere e limpa os números antes de chamar, e mesmo se a
  captura falhar o vigia sobe e continua vigiando pelo sinal
  da janela, em vez de não subir.

## v2.40.13

- O vigia do link (quem limpa o link publicado ao fechar a
  janela) agora confirma que subiu de verdade: se o processo
  escondido morrer na largada, ele tenta de novo com janela
  minimizada visível e o motivo fica gravado em log, em vez
  de só avisar que não subiu.
- Quando o link não responde nas conferências com o túnel
  vivo, o aviso agora diz o tipo da falha: se for o DNS
  deste PC que não resolve, o link pode funcionar para os
  amigos mesmo assim.

## v2.40.12

- Código pessoal para todo mundo, sem trancar ninguém de
  uma vez: quem ainda não tem código entra, conversa e usa
  a voz normalmente, mas as opções do perfil (apertar-para-
  falar, volumes, tema…) só salvam no servidor depois de
  definir o código em Configurações → Meu perfil. Assim
  ninguém recebe nem apaga as opções de outra pessoa só por
  digitar o apelido dela. Quem esquecer o código pede para
  o dono remover no painel, como antes.
- Botão de diagnóstico em Configurações → Sobre: um clique
  junta versões, conexão, voz, opções, erros recentes e a
  cauda do log do aplicativo, mostra a prévia e envia para
  o Rafael por mensagem direta — ou copia/baixa em .txt.
  Sem senhas, códigos pessoais, links de acesso nem
  conteúdo de mensagens.

## v2.40.11

- A opção que você escolhe fica salva no seu perfil de
  verdade: apertar-para-falar no Mouse 5 (e qualquer outra
  opção) não volta mais sozinho para atividade de voz ao
  entrar de novo. Antes, fechar o app ou cair a conexão
  logo depois de escolher podia perder a escolha em
  silêncio, e uma sessão com opções padrão podia
  sobrescrever o perfil. Agora a escolha só é dada como
  salva quando o servidor confirma; sem confirmação, ela
  sobe na próxima entrada em vez de ser apagada.

## v2.40.10

- Suas opções agora ficam salvas no seu perfil: modo e tecla
  do apertar-para-falar, volumes, tema e o resto das
  Configurações voltam sozinhos mesmo quando o link do
  servidor muda ou você entra de outro aparelho. Antes elas
  ficavam só no aparelho/endereço e sumiam no link novo.
- O soundboard ganhou o controle de volume dentro dele
  mesmo, sem precisar abrir as Configurações — e o volume
  escolhido fica salvo no perfil como qualquer opção.
- Assistir YouTube funciona de primeira: antes o clique era
  desfeito na hora e o botão parecia morto. E o Assistir
  transmissão não pisca e volta mais.
- Botão de tela cheia (⛶) ao lado do Parar no quadro da
  transmissão/câmera, sem precisar abrir o menu ⋯.
- Painel de voz igual ao Discord: soundboard e ⋯ foram para
  o painel da lateral, mic e fone ganharam a setinha de
  opções (aparelho e volume sem abrir as Configurações) e a
  barra de controles de baixo do palco saiu.
- Ícone da bandeja igual ao Discord: mutado ganha selo
  vermelho com microfone riscado; ensurdecido, fone
  riscado; fora de voz volta ao ícone normal.
- Assistir transmissão não volta mais para a prévia nem
  fica em tela preta piscando: se o stream soluça ou troca,
  você continua assistindo focado; se a tela ficar preta
  sem quadro, o FST se recupera sozinho em degraus.

## v2.40.9

- Assistir transmissão não fica mais preso em "Conectando…":
  antes, principalmente com várias contas no mesmo PC, a
  negociação podia travar e a tela nunca abria (o contador
  AO VIVO subia, mas o quadro não). Agora o clique sinaliza
  antes de pedir a tela, as ofertas não colidem mais e, se
  a tela demorar, o FST se recupera sozinho em degraus.
- Clicar em Assistir agora sempre funciona: antes o clique
  podia se perder quando o quadro se redesenhava entre
  apertar e soltar o mouse.
- Nova opção em Configurações → Tela compartilhada:
  "Sempre usar GPU (H.264 acelerado)", desligada por
  padrão. Ligando, tela e câmera preferem o codec que a
  placa de vídeo codifica/decodifica, aliviando o
  processador. Fica salva no seu perfil.
- Soundboard melhorado: os 8 sons ficaram mais ricos e
  limpos. E agora o dono pode adicionar sons próprios em
  MP3 (até 2 MB e 10 segundos) pelo botão no soundboard —
  só o dono adiciona/remove, e todo mundo na sala toca e
  ouve.

## v2.40.8

- Clicar em Entrar na janela de login agora sempre age ou
  avisa: antes, com a conexão já aberta ou ainda
  conectando, o clique podia não fazer nada e nada
  acontecia. O botão mostra "Entrando…", a janela mostra o
  estado e, se o servidor não responder em 15 segundos,
  ela avisa e reconecta sozinha.

## v2.40.7

- Apelido, senha e senha de dono agora ficam lembrados de
  verdade no aplicativo: o link do servidor muda a cada
  vez que ele é ligado e, antes, cada link novo pedia tudo
  de novo. Agora o aplicativo guarda o login confirmado e
  entra sozinho no link novo. Na primeira abertura depois
  de atualizar, digite uma última vez; daí em diante fica
  salvo neste aparelho.

## v2.40.6

- Clicar em Assistir transmissão agora abre de primeira:
  antes o primeiro clique só conectava e voltava para o
  botão, e só o segundo clique abria a tela.
- Quem ainda não clicou Assistir não conta mais como
  espectador no contador AO VIVO.
- A lista de quem está no canal de voz não mostra mais a
  bolinha de online/offline no avatar.
- Assistir YouTube agora toca de verdade ao clicar, e o
  botão YouTube juntos abre e fecha a aba (clicar de novo
  fecha).
- Bio e atividade do perfil salvam ao sair do campo e ao
  fechar as Configurações — não precisa lembrar de clicar
  em Salvar.
- Trocar de sala de voz não fecha mais a sua transmissão
  para quem está assistindo.
- Colar imagem com Ctrl+V no chat mostra a prévia e pede
  confirmação antes de enviar.
- A setinha ao lado do FST abre o menu do servidor de
  verdade (antes o menu fechava no mesmo clique).

## v2.40.5

- Passar o mouse pelo palco não encolhe mais a tela: os
  controles aparecem e somem sem mudar o tamanho do quadro,
  que fica parado.
- Transmitir uma janela não devolve mais a voz da sala como
  eco para quem assiste: a captura pede só o áudio daquela
  janela e exclui o som do próprio FST (em aparelho antigo
  que não suporta, o aviso de eco continua aparecendo).
- A supressão forte de ruído (RNNoise) já vem ligada para
  todo mundo; quem preferir pode desligar nas Configurações.
- Clicar no ícone do YouTube juntos não faz mais a
  transmissão sumir/encolher: ele abre ao lado do palco.
- O painel do admin agora abre direto na Visão geral.
- A setinha ao lado do nome FST agora abre o menu do
  servidor (YouTube juntos, configurações e painel do admin
  para quem é dono), em vez de não fazer nada.
- Link de playlist do YouTube agora reconhece as várias
  músicas: elas entram na fila na ordem e a próxima toca
  sozinha quando a atual acaba.
- Vídeo do YouTube colocado por outra pessoa não abre mais
  direto na sua tela: aparece o aviso e você escolhe se quer
  assistir. Se já estava assistindo, a fila continua normal.
- Apelido, senha e senha de dono ficam lembrados neste
  aparelho: não precisa digitar toda vez que abre o app.
- Clicar nos três pontinhos do quadro focado abre o menu de
  primeira, sem voltar para a grade antes.

## v2.40.4

- A bolinha de ping ao lado do nome na sala não estica mais
  virando um oval verde: ela volta a ser uma bolinha.
- Quando a pessoa para a transmissão, a tela congelada some
  do palco em vez de ficar parada com botão Parar.
- Quem assiste ganha o controle de volume da transmissão
  direto no quadro, sem precisar abrir o menu.
- Verificar atualização pelo Sobre agora mostra o aviso de
  instalar igual ao menu da bandeja, em vez de só responder
  um texto e respeitar adiamento.
- Ligar o servidor não abre mais uma aba do navegador junto:
  o cliente é o aplicativo. Quem quiser a aba define
  FST_ABRIR_NAVEGADOR=1.
- Aviso de eco corrigido: com áudio do sistema, a voz da
  sala pode voltar como eco mesmo de fone e mesmo
  compartilhando só a janela do jogo, porque o Windows
  captura o som do PC inteiro. Compartilhar uma aba do
  navegador não tem esse problema.

## v2.40.3

- A foto de perfil volta a aparecer embaixo, no painel do
  usuario: ela era desenhada antes da sessao de anexos ficar
  pronta, falhava uma vez e ficava so a inicial colorida,
  mesmo com a foto aparecendo no palco e na lista.

## v2.40.2

- Ligar o FST de novo nao fecha mais a janela: a limpeza de
  uma ligacao anterior nao encerra mais o terminal junto, e
  vigia de ligacao antiga nao mata nem limpa nada da nova.

## v2.40.1

- Ligar o FST não fica mais preso em "já tem uma ligação na
  porta 3000" com nada aberto: trava de uma ligação anterior
  encerrada no terminal (Ctrl+C) é reconhecida e liberada
  sozinha quando a porta está livre e nenhum FST está
  rodando. Ligação viva continua protegida.

## v2.40.0

- A tecla do apertar-para-falar não some mais: com o FST
  aberto (inclusive minimizado ou na bandeja), a letra volta
  a digitar normalmente em qualquer programa, e fora do modo
  apertar-para-falar ela nem dispara. Tecla comum continua
  digitando e a ação dispara junto em outro programa — no
  chat do FST, não dispara; F1–F24 evitam isso.
- Atualizar não aborta mais com "Permissões insuficientes
  para fechar FST": o instalador espera o app fechar. Se
  mesmo assim não instalar, o app avisa na próxima abertura
  em vez de sumir em silêncio, e a atualização já baixada
  não baixa de novo.
- Atalho definido nas Configurações do aplicativo não é
  mais revertido pela página, e as duas telas aceitam as
  mesmas teclas (espaço, Enter, Tab, setas e combinações
  com Ctrl/Alt/Shift ficam de fora, para nunca roubar o
  Ctrl+V dos programas).
- Bandeja mostra Mutar/Desmutar e Ensurdecer/Desensurdecer
  conforme o estado, e fora de voz avisa em vez de alternar
  escondido. Zoom por teclado voltou, permissões do
  navegador interno ficaram explícitas e a janela de
  Configurações lembra se estava maximizada.
- Correções de segurança e estabilidade: downloads só
  ganham o nome final completos, comandos internos exigem
  o token da janela principal, presença não coleta títulos
  de janela e erros da tela local aparecem em vez de
  deixar a tela morta.

## v2.39.0

- Processo de publicação simplificado: as atualizações
  voltam a sair direto, sem o teste automático do
  instalador/atualizador que vinha travando as releases.

## v2.38.9

- Correções internas no teste automático do instalador e no
  "iniciar com o Windows" (entrada sempre do seu usuário),
  para as próximas atualizações saírem sem erro.

## v2.38.5

- Correções internas no processo de publicação e no teste
  automático do instalador/atualizador, para as próximas
  atualizações saírem sem erro.

## v2.38.4

- O aviso de atualização mostra as novidades de verdade.
- Atualizar não descarta alterações não salvas das
  Configurações: o app pergunta antes de instalar.
- Dá para cancelar o download da atualização pelo menu da bandeja, e
  o progresso do download não passa mais de 100%.
- Avisos de atualização não empilham mais nem ficam presos: um por
  vez, e o que ninguém responde fecha sozinho no prazo.
- O status da verificação de atualização ficou mais honesto
  (aguardando aviso, já baixada aguardando, tente em alguns segundos).
- Instalador e aplicativo trazem editor e copyright nas
  propriedades do arquivo.
- Monitor desconectado com o FST escondido: clicar no ícone
  da bandeja traz a janela de volta para a tela visível.
- Se o Explorer reiniciar e o ícone da bandeja não voltar,
  o FST recria o ícone.
- O apertar-para-falar ficou mais confiável: o aplicativo
  confirma que a página recebeu o apertar/soltar, reenvia se
  algo se perder e re-sincroniza ao recarregar a página com a
  tecla ou o botão ainda segurado. Soltar uma fonte (tecla ou
  mouse) não fecha mais o microfone se a outra continuar
  segurada, inclusive quando o botão do mouse é trocado ou o
  monitoramento dele falha.
- Salvar só o endereço durante a captura de atalho não mostra
  mais aviso indevido; se a tecla escolhida estiver ocupada
  por outro programa, o aviso aparece de verdade ao terminar
  a captura e o atalho anterior é mantido.
- Atalho repetido em duas funções é barrado na captura e ao
  salvar, e atalho que não registra (tecla ocupada) não fica
  gravado morto: volta o anterior e o FST avisa, inclusive na
  abertura. A tecla "=" do teclado numérico agora também tem
  a vigilância do apertar-para-falar.
- Fechar as Configurações com alterações não salvas pede
  confirmação uma vez por fechamento, sem reaproveitar uma
  confirmação antiga.
- A janela inicial não some mais enquanto você lê ou mexe nela.
- Mutar/ensurdecer pelo menu da bandeja sem estar conectado
  agora avisa e abre a janela, em vez de não fazer nada. As
  Configurações lembram onde ficaram e reabrem no mesmo
  monitor e tamanho.
- Avisos de menção em rajada pesam menos no aplicativo.
- Download agora só começa com clique seu no FST: prévia ou
  conteúdo embutido não baixa arquivo sozinho, e há um limite
  de tamanho baixado por minuto e por abertura do aplicativo
  para uma página fora de controle não encher o disco. O aviso
  de download concluído confere o arquivo de verdade e diz a
  pasta certa onde ele caiu.
- Link que abre sozinho (sem clique) tem limite bem menor e
  espaça as tentativas; clicar em links continua normal.
- Suspender os atalhos globais para capturar tecla tem teto de
  tempo: se ficar suspenso tempo demais, eles voltam sozinhos
  e o aplicativo pede uma pausa antes de capturar de novo.
- A presença de jogo só olha os programas da sua sessão do
  Windows, não roda enquanto você está desconectado e não
  fica conferindo sem parar quando nada mudou.
- Se a tela inicial do aplicativo tiver um problema interno,
  ela mostra o erro e oferece recarregar, em vez de ficar
  parada sem explicação.
- Entrada manual de "iniciar com o Windows" criada fora do
  FST é respeitada e não é apagada nem sobrescrita.
- Se conectar falhar bem na hora de abrir o servidor, o
  endereço salvo volta para o anterior e o aplicativo avisa,
  em vez de guardar o endereço novo em silêncio.
- O registro de diagnóstico não guarda mais o link completo
  do túnel nem o caminho com seu nome de usuário, e repetição
  em rajada não apaga o histórico útil.
- Conferência do servidor mais rigorosa e proteções internas
  reforçadas. Trocar de endereço muitas vezes sem fechar o
  FST agora avisa para reiniciar.
