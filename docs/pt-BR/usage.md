---
title: Uso
layout: default
parent: Início
nav_order: 2
---

# Uso
{: .no_toc }

## Sumário
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## A janela

A janela mostra seus dispositivos e permite escolher os codecs e as configurações de cada um. Inicie o **BlueCaster** pelo menu Iniciar ou execute `bluecaster.exe`.

- O menu à esquerda lista as telas: Início, Codecs, Dispositivos de áudio, Adaptadores, Diagnóstico, Configurações e Sobre. Em uma janela estreita, o menu mostra apenas ícones.
- O modo de desenvolvedor adiciona mais telas (consulte [Opções avançadas e modo de desenvolvedor](advanced)).

{: .note }
Fechar a janela não interrompe a transmissão. A janela é apenas uma interface do `bluecaster-core.exe`, que continua em execução em segundo plano (consulte [Ícone e janela da área de notificação](#tray)).

### Início {#home}

A tela Início mostra um cartão para cada dispositivo de áudio salvo, com o estado e a bateria. O cartão do dispositivo conectado traz também os controles de que você precisa enquanto ouve.

- **Conectar** / **Desconectar**: só um dispositivo pode ficar conectado por vez. Clicar em **Conectar** em outro dispositivo muda para esse dispositivo.
- **Volume**: o volume dos fones de ouvido (consulte [Volume](#volume)). Clique no alto-falante para ativar ou desativar o som.
- **Codec**: o codec em uso e a taxa de bits, em uma lista.
  - Use a lista para trocar de codec rapidamente, por exemplo entre um codec para jogos e outro para música. O dispositivo se reconecta com o novo codec.
  - Escolher um codec desativa a seleção automática. Para ativá-la de novo, use a tela Codecs.
  - Se o codec em uso não for o que você escolheu, a linha do codec mostra brevemente o motivo, por exemplo **aptX Adaptive (Opus não é compatível)**. Depois, um sinal de aviso continua na linha. Passe o mouse sobre o sinal para ver o motivo.
- **Qualidade da conexão**: um pequeno gráfico enquanto o dispositivo transmite.
- **Configurações dos fones** (experimental; só no modo de desenvolvedor até ser testado com fones reais): as configurações do seu modelo aparecem alguns segundos após o início da transmissão.
  - A bateria de cada fone e do estojo.
  - Botões abaixo do ícone de fone de ouvido (também na barra lateral e na janela da área de notificação):
    - **Controle de ruído**: cada clique muda para o próximo modo que o seu modelo oferece (**Desativado**, **Cancelamento de ruído**, **Transparência**, **Adaptativo**), como o botão dos fones.
    - **Conexão multiponto** (conectar a dois dispositivos ao mesmo tempo): ativa ou desativa a configuração. Alguns fones reiniciam quando essa configuração muda. Em seguida, a transmissão se reconecta automaticamente. A mesma opção fica em **Mais configurações**, na tela Dispositivos de áudio.
  - O equalizador dos próprios fones fica na caixa de diálogo [Equalizador](#equalizer).
  - Fabricantes compatíveis: Apple (AirPods, Beats), Sony, Samsung, Google (Pixel Buds), Bose, Sennheiser, Nothing, Soundcore, Jabra, 1MORE, Edifier, Audio-Technica, UGREEN, EarFun, SoundPEATS, Moondrop, realme, TOZO, JBL, Bowers & Wilkins, Huawei, Technics, Baseus, Haylou, QCY, Shokz, vivo, Xiaomi (Redmi, POCO) e modelos mais recentes da OnePlus e da OPPO. As informações exibidas dependem do que cada modelo informa.
  - O BlueCaster consegue reconhecer fones da SoundPEATS, EarFun, UGREEN, 1MORE, Moondrop, Technics, Shokz, Baseus e Haylou pela forma como respondem. Se o controle de ruído não aparecer, escolha **Sempre** para o fabricante em [Fabricantes](advanced#developer-vendors) e reconecte os fones.
  - O BlueCaster encontra os fones QCY pelo Bluetooth LE, por isso o LE Audio ou os aparelhos auditivos precisam estar ativados.
  - Quando outro aplicativo deste PC controla os fones por meio do BlueCaster, essas configurações mostram os valores definidos nesse aplicativo. Para alterá-los, use esse aplicativo. O BlueCaster volta a assumir o controle quando esse aplicativo é fechado.
- **Erros** mostram a causa e, quando existe, um botão que resolve o problema (**Substituir pelo driver WinUSB**, **Reiniciar Bluetooth**, **Tentar novamente**, ...).
- **Avisos** acima dos cartões, exibidos até você fechá-los: outro adaptador Bluetooth está ativo no Windows, ou fones OPPO ativaram o Hi-Res (consulte [OPPO Hi-Res](#oppo-hi-res)).

A barra lateral mostra as mesmas informações de todos os dispositivos, em todas as telas. A janela da área de notificação mostra essas informações para o dispositivo conectado.

### Codecs {#codecs}

A tela Codecs define qual codec cada dispositivo usa e como. Os valores padrão oferecem o melhor som: para a maioria dos dispositivos, basta deixar em **Automático**.

#### Cartões de codec {#codec-cards}

- Cada dispositivo de áudio salvo tem sua própria seção de cartões de codec, da maior para a menor qualidade de som, a menos que você mude a ordem.
- Cada cartão tem três barras: qualidade de som, baixa latência e estabilidade.
- **Mostrar apenas codecs compatíveis** (ativado por padrão) oculta os codecs que o dispositivo não ofereceu na última conexão. Desative a opção para ver também os cartões marcados como **Incompatível**.
- Um dispositivo que nunca se conectou (por exemplo, um dispositivo importado do Windows) mostra apenas **SBC**, que todo dispositivo de áudio Bluetooth tem, mais o codec escolhido para ele, se houver.
- Fones Huawei e Honor mantêm o cartão **LDAC**, marcado como **Não confirmado**, até anunciarem o LDAC. Esses fones podem anunciar o LDAC só depois que você o escolhe.
- O modo de baixa latência do aptX Adaptive tem um cartão próprio, **aptX Adaptive LL**. A seleção automática nunca escolhe esse cartão.
- Um dispositivo LE Audio tem dois cartões, **LC3** e **LC3 LL** (consulte [LE Audio](#le-audio)).

#### Seleção automática {#auto-select}

**Selecionar automaticamente o codec de maior qualidade**, no topo da página, vem ativado por padrão e vale para todos os dispositivos.

- Cada dispositivo usa o codec de maior qualidade que suporta, nesta ordem: LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC.
- A seleção automática usa as configurações padrão: qualidade alta, 24 bits quando o codec suporta e 48 kHz (ou outra taxa que o dispositivo anuncia, começando por 44,1 kHz).
- O codec em uso, ou o que a seleção automática vai escolher, fica destacado.
- Ao clicar em um cartão, o BlueCaster pergunta se você quer desativar a seleção automática. Você ainda pode arrastar os cartões (consulte [Ordem dos codecs](#codec-order)).
- Enquanto a seleção automática está ativada, o BlueCaster guarda o codec escolhido de cada dispositivo para depois.

#### Escolher um codec {#choosing-a-codec}

Com a seleção automática desativada, clique em um cartão para escolher o codec desse dispositivo.

- A escolha é salva na hora, e um dispositivo que está transmitindo se reconecta com o novo codec. A próxima escolha aguarda até o dispositivo terminar de se reconectar.
- Você também pode escolher um cartão que o dispositivo não suporta. Se o dispositivo recusar o codec, a conexão é interrompida com um erro. Escolha outro cartão ou ative a seleção automática.
- Quando o codec interrompe uma conexão, a tela Início, a barra lateral e a área de notificação mostram a causa em poucas palavras, por exemplo *LDAC não é compatível*.
- Se o dispositivo deixar de oferecer um codec que você escolheu (por exemplo, porque os fones mudaram para outro codec), o BlueCaster usa o primeiro cartão compatível na ordem do dispositivo (consulte [Codec escolhido não oferecido](#codec-fallback)).

#### Ordem dos codecs {#codec-order}

- Arraste os cartões de um dispositivo para colocar os codecs na ordem que preferir. Com a seleção automática desativada, você também pode pressionar Alt com uma tecla de seta sobre um cartão.
- O BlueCaster usa o primeiro cartão compatível na seleção automática, para um dispositivo que ainda não tem codec escolhido, e no lugar de um codec escolhido que o dispositivo não suporta.
- O BlueCaster só usa o FastStream quando você o escolhe, seja qual for a posição do cartão.
- **Redefinir ordem dos codecs** volta à ordem padrão.

#### Configurações de cada codec {#codec-settings}

O botão **...** em um cartão abre as configurações desse codec. A seleção automática nunca usa essas configurações.

- As alterações entram em vigor na hora. Para o codec em uso, o dispositivo se reconecta, exceto em uma alteração de **Bitpool**.
- Cada codec mantém suas próprias configurações. O aptX Adaptive e o aptX Adaptive LL também mantêm configurações separadas.
- As configurações mostram apenas o que o codec suporta e o que o dispositivo anunciou. Desative **Mostrar apenas opções compatíveis com *dispositivo*** para ver tudo, marcado como *(incompatível)*. O dispositivo pode recusar essas opções extras. Quando você ativa a opção de novo, tudo o que o dispositivo não anunciou volta para Automático.
  - Com a opção desativada, o bitpool do SBC e do SBC XQ vai até 250 em vez de 53. Assim você pode testar como o dispositivo lida com taxas de bits altas. Se um quadro SBC não couber em um pacote de mídia, o BlueCaster reduz o bitpool até que ele caiba. Aumentar o bitpool acima de 53 pode fazer o dispositivo se reconectar.

| Configuração | Codecs | Opções |
|:-------------|:-------|:-------|
| **Qualidade** | LDAC | **Alta** / **Média** / **Baixa** (990 / 660 / 330 kbps) |
| | LHDC V5 | **Alta** / **Média-alta** / **Média** / **Baixa** (1000 / 900 / 500 / 400 kbps). Fica indisponível enquanto o ABR está ativado: o ABR fica em 400 kbps ou menos |
| | aptX Adaptive | **Alta**. O **aptX Adaptive LL** usa 265 kbps, 48 kHz, sem ABR (consulte [aptX Adaptive](#aptx-adaptive)) |
| | AAC, Opus, SBC, SBC XQ | Apenas **Alta**: a maior taxa de bits que o dispositivo aceita. O ABR ou o VBR ainda fazem a taxa variar |
| | aptX, aptX HD, aptX LL, FastStream | Definida pelo codec |
| **ABR** | LDAC, LHDC V5, aptX Adaptive, SBC, SBC XQ | Reduz a taxa de bits quando a conexão está fraca (consulte [ABR](#abr)). O AAC tem **VBR** no lugar |
| **Baixa latência** | LHDC V5, em dispositivos que anunciam o modo | Veja abaixo |
| **Taxa de amostragem** | Todos | Apenas as taxas que o dispositivo anuncia. Automático: 48 kHz ou, se não houver, outra taxa anunciada (começando por 44,1 kHz). O modo Automático nunca escolhe 96 kHz, que aumenta a latência sem ganho audível (o Windows mixa em 48 kHz) |
| **Profundidade de bits** | LDAC, LHDC V5 | 16 ou 24 bits, conforme o dispositivo anuncia. Automático: 24 bits |
| | aptX HD, aptX Adaptive | 24 bits |
| | Os demais | 16 bits |
| **Bitpool** | SBC, SBC XQ | Um controle deslizante com duas alças: o máximo é o bitpool em uso, e o mínimo é até onde o ABR pode descer. **Automático** redefine os dois. O SBC XQ vai até 47 em 44,1 kHz e até 43 em 48 kHz |

As taxas de bits do AAC e do LHDC V5 ficam dentro do máximo que o dispositivo anuncia.

**Baixa latência** do LHDC V5:

- O som chega mais cedo aos fones de ouvido.
- Com o ABR desativado, a taxa de bits diminui em etapas enquanto a conexão não dá conta (1000, 900 e depois 500 kbps) e volta a subir após um minuto sem problemas.

O modo de desenvolvedor adiciona mais opções de codec, como a configuração dos quadros do SBC (consulte [Opções de codec](advanced#developer-codec-options)).

#### OPPO Hi-Res {#oppo-hi-res}

Fones OPPO podem transmitir LHDC V5 com uma taxa de bits maior quando o Hi-Res está ativado.

- Quando o LHDC V5 transmite para fones OPPO que anunciam uma taxa de bits máxima, o BlueCaster pede aos fones, uma única vez, que ativem o Hi-Res. Isso não acontece com a qualidade **Baixa** nem com o ABR.
- Os fones se reconectam uma vez, e a tela Início avisa quando o Hi-Res aumentou a taxa de bits.
- Se o Hi-Res não aumentou a taxa de bits, o BlueCaster desativa o Hi-Res de novo.

#### Codecs de chamada {#call-codecs}

Enquanto o microfone de um dispositivo clássico está aberto, os cartões mostram os codecs de chamada em vez dos codecs de música: LC3 (32 kHz), mSBC (16 kHz) e CVSD (8 kHz).

- Com a **seleção automática**, a conexão de chamada escolhe o melhor codec que os dois lados suportam.
- Com a seleção automática desativada, clique em um cartão para escolher o codec de chamada. Se os fones não suportarem esse codec, o BlueCaster usa o próximo abaixo dele.
- Quando o microfone é fechado, os cartões de música voltam.

Enquanto o microfone de um dispositivo LE Audio está aberto, aparece um cartão **Microfone** (LC3, mono). Com a seleção automática desativada, o botão **...** desse cartão define a taxa de amostragem do microfone. Mudar a taxa reconecta o dispositivo.

### Dispositivos de áudio {#audio-devices}

A tela Dispositivos de áudio lista os fones de ouvido e alto-falantes para os quais o BlueCaster pode transmitir, cada um com suas próprias configurações.

#### Adicionar um dispositivo {#adding-a-device}

1. Coloque os fones de ouvido em modo de pareamento.
2. Em **Adicionar um dispositivo de áudio**, clique em **Buscar dispositivos**. O BlueCaster procura dispositivos próximos durante 30 segundos.
3. Clique em **Adicionar** ao lado do dispositivo. O BlueCaster salva o dispositivo e o conecta.

- Se a busca não encontrar o dispositivo, digite o endereço dele em **Manual:** e clique em **Adicionar**.
- Os fones veem o adaptador com o nome do seu computador seguido de BlueCaster, por exemplo *Taro-PC (BlueCaster)*.
- Se o Windows já pareou o dispositivo, o BlueCaster pergunta antes. Um pareamento feito por este adaptador pode ser importado (consulte [Importar pareamentos do Windows](#import-pairings)).

{: .warning }
Remover um dispositivo também exclui as configurações e o pareamento dele. O dispositivo precisa ser pareado de novo antes de poder se conectar.

#### Configurações do dispositivo {#device-settings}

| Configuração | O que faz |
|:-------------|:----------|
| **Fonte de saída** | O áudio que o BlueCaster envia ao dispositivo (consulte [Fonte de saída](#output-source)) |
| **Equalizador** | Um equalizador paramétrico para este dispositivo (consulte [Equalizador](#equalizer)) |
| **Fonte de entrada** | O microfone dos fones de ouvido (consulte [Fonte de entrada](#input-source)) |

#### Fonte de saída {#output-source}

- Escolha **Padrão do Windows** (o padrão para um dispositivo novo), um dispositivo de saída em **Dispositivos de som**, um dispositivo virtual ou um aplicativo (consulte [Modos de captura](#capture-modes)).
- Ao lado da lista aparece o formato em que o Windows mixa o dispositivo capturado. O formato fica âmbar quando os fones transmitem em outro formato. A transmissão continua funcionando, com conversão.

#### Fonte de entrada {#input-source}

A **Fonte de entrada** envia o microfone dos fones de ouvido ao Windows para chamadas e chat de voz.

- O BlueCaster reproduz o microfone em um cabo de áudio virtual, como o VB-CABLE.
- A lista identifica cada cabo pelo lado em que os aplicativos gravam (*CABLE Output* no VB-CABLE). Escolha esse lado como microfone nos seus aplicativos.
- Enquanto o dispositivo está conectado, esse cabo é o microfone padrão do Windows. O microfone padrão anterior volta quando o dispositivo se desconecta.

| Modo | O que faz |
|:-----|:----------|
| **Desativado** | O microfone fica desativado |
| **Automático** | Abre o microfone apenas enquanto um aplicativo grava a partir dele, para que a reprodução mantenha a qualidade total no restante do tempo |

**Desativado** e o botão de microfone na tela Início e na janela da área de notificação são a mesma configuração. O botão restaura o modo anterior.

#### Enquanto o microfone está aberto {#microphone-open}

- Um dispositivo clássico reproduz pela conexão de chamada: em mono, com qualidade de chamada (CVSD, mSBC ou LC3). Quando o microfone é fechado, o dispositivo volta ao seu codec sem se reconectar.
- Um dispositivo LE Audio continua reproduzindo LC3. A reprodução passa a usar a taxa de amostragem do microfone, normalmente 32 kHz. A reprodução é interrompida por um instante quando o microfone abre ou fecha.
- Alguns fones podem recusar o microfone ou mostrar uma chamada em andamento quando não há nenhuma.

Na barra lateral, na tela Início e na janela da área de notificação, uma linha **Mic:** abaixo do codec mostra o codec e a taxa do microfone (*Mic: mSBC 16 kHz*). Um ponto vermelho indica que o microfone está aberto.

O botão de microfone ao lado da linha:

| Botão | Significado |
|:------|:------------|
| Riscado | O microfone está desativado |
| Tracejado | O modo Automático aguarda um aplicativo |
| Sinal de aviso | Não foi possível abrir o microfone. Passe o mouse sobre o botão para ver o motivo |

#### Ajustes do microfone {#microphone-adjustments}

**Ajustes do microfone**, na parte inferior, processa o microfone antes que o áudio chegue aos aplicativos. As alterações são aplicadas na hora.

| Controle | O que faz |
|:---------|:----------|
| **Usar ajustes do microfone** | Ativa ou desativa todos os ajustes |
| **Ganho** | De -12 a +24 dB. Um limitador evita que o microfone amplificado sature |
| **Supressão de ruído** | Remove ruídos de fundo constantes, como um ventilador ou um zumbido. Adiciona cerca de 20 ms de atraso |
| **Noise gate** | Silencia o microfone enquanto o som fica abaixo do nível escolhido |
| **Compressor** | Equilibra o volume da sua voz: os trechos baixos ficam mais altos e os altos, mais baixos. Quanto maior o valor, mais forte o efeito |

O teste de **Microfone** em **Diagnóstico** grava o microfone do jeito que os aplicativos o ouvem.

#### Cabos para o microfone {#microphone-cables}

Se houver um cabo instalado, o microfone de um dispositivo novo é reproduzido nele: primeiro o VB-CABLE e, se ele não existir, o Hi-Fi Cable, a menos que o Hi-Fi Cable seja a **Fonte de saída** do dispositivo. Um dispositivo clássico começa em **Automático**. Um dispositivo LE Audio começa em **Desativado**, porque no LE Audio o modo **Automático** mantém o microfone aberto.

| Cabos instalados | O som vem de | O microfone é reproduzido em |
|:-----------------|:-------------|:-----------------------------|
| Os dois | Hi-Fi Cable | VB-CABLE |
| Um | O áudio de um monitor ou TV, se houver; caso contrário, a saída padrão do Windows | Esse cabo |
| Nenhum, com áudio de monitor ou TV e uma placa de som | O monitor ou a TV | A placa de som, em **Desativado** |

- *CABLE Input* e *CABLE Output* são as duas pontas de um mesmo cabo. Por isso, usar uma fonte de saída virtual junto com o microfone exige dois cabos: o Hi-Fi Cable para o som e o VB-CABLE para o microfone (consulte [Cabos virtuais](#virtual-cables)).
- Quando você instala um cabo depois, o BlueCaster reconfigura os dispositivos que ele configurou automaticamente. Uma fonte de saída ou um microfone que você escolheu continua como está.
- A lista **Fonte de entrada** não mostra o cabo que o BlueCaster captura, e a lista **Fonte de saída** não mostra o cabo em que o microfone é reproduzido.

Avisos em **Fonte de entrada**:

- Os lados de reprodução e de gravação do Hi-Fi Cable estão com taxas de amostragem diferentes nas configurações de Som do Windows. Se os aplicativos não ouvirem nada, defina a mesma taxa para os dois.
- O cabo do microfone é a saída padrão do Windows. Os aplicativos ouviriam a reprodução misturada com o microfone.

#### Equalizador {#equalizer}

O **Equalizador** ajusta o som enviado a um dispositivo com até 16 pontos. O equalizador vem desativado por padrão. Um equalizador novo começa com dez pontos planos nas frequências padrão de 10 bandas.

| Ação | Como |
|:-----|:-----|
| Adicionar um ponto | Clique duas vezes no gráfico ou clique em **Adicionar ponto** |
| Mover um ponto | Arraste o ponto: para a esquerda ou direita muda a frequência; para cima ou para baixo, o ganho (±12 dB) |
| Mudar a largura (Q) | Gire a roda do mouse sobre o ponto |
| Mudar o tipo ou excluir | Clique com o botão direito no ponto: **Pico**, **Shelf de graves**, **Shelf de agudos**, **Corte de graves**, **Corte de agudos** |
| Definir valores exatos | Clique em um ponto e use os campos abaixo do gráfico |
| Usar o teclado | Vá até um ponto com Tab. As teclas de seta movem o ponto (Shift: passos maiores), Page Up / Page Down mudam o Q e Delete remove o ponto |
| Salvar os pontos em um arquivo | **Exportar**: formato do Equalizer APO, que o AutoEq e muitos outros aplicativos de equalização também usam |
| Carregar pontos de um arquivo | **Importar**: substitui os pontos por um equalizador paramétrico do Equalizer APO ou do AutoEq (.txt), com até 16 filtros. O BlueCaster ajusta a pré-amplificação automaticamente |

- As alterações são aplicadas enquanto o dispositivo transmite, sem reconectar.
- Para evitar que os reforços saturem, o BlueCaster abaixa o nível de acordo com o maior reforço da curva. Por isso, aumentar uma banda deixa o restante mais baixo, em vez de deixar essa banda mais alta.

O **Equalizador dos fones**, na parte de baixo da caixa de diálogo, controla o equalizador dos próprios fones, com as mesmas predefinições e bandas do aplicativo do fabricante. Ele aparece enquanto fones compatíveis estão transmitindo (os fabricantes estão listados em [Início](#home)).

- A configuração fica salva nos fones. Por isso, ela também vale quando você ouve pelo celular.
- Escolha **Personalizado** para mostrar um controle deslizante para cada banda.
- Os efeitos do equalizador do BlueCaster e do equalizador dos fones se somam. Para fazer ajustes finos no PC, coloque o equalizador dos fones em uma predefinição plana.

#### Todos os dispositivos de áudio {#all-audio-devices}

**Todos os dispositivos de áudio**, acima da lista, reúne as opções que valem para todos os dispositivos:

- **Sincronização de volume do Windows** (consulte [Volume](#volume))
- **Controlar a reprodução pelos botões do dispositivo de áudio** (consulte [Botões dos fones de ouvido](#headphone-buttons))
- **Reconectar automaticamente** (consulte [Tempo limite de conexão](#connection-timeouts))
- **Conectar ao último dispositivo usado ao iniciar** (consulte [Reconexão](#reconnecting))

### Diagnóstico

A tela Diagnóstico mostra o desempenho da conexão e reúne o que um relatório de bug precisa.

#### Guias e ferramentas {#diagnostics-tabs}

| Guia ou ferramenta | O que mostra |
|:-------------------|:-------------|
| **Qualidade da conexão** | Durante a transmissão: taxa de bits, pacotes descartados, fila de envio, atraso informado, tempo de rádio, sinal e canais AFH (consulte [Qualidade da conexão e AFH](#link-quality)). Com o microfone do headset aberto, mostra também a conexão de chamada e um cartão **Microfone** |
| **Rádio** | Quais dos 79 canais Bluetooth a conexão usa, com os canais Wi-Fi e dicas para uma conexão mais limpa (consulte [A guia Rádio](advanced#radio-tab)) |
| **Detalhes do codec** | No modo de desenvolvedor, durante a transmissão: o payload de mídia e os quadros do codec, e o que o dispositivo anuncia ao lado do que está em uso |
| **Microfone** | Testa o microfone do headset de um dispositivo clássico: **Gravar** grava até 10 segundos, e **Reproduzir** reproduz a gravação nos fones. Ainda não funciona com LE Audio |
| **Fluxo de conexão** | As onze etapas da última tentativa de conexão, cada uma marcada como OK, Aviso ou Falha. **Copiar fluxo** copia o fluxo |
| **Registro** | O registro em tempo real, filtrado por nível, por texto ou pela tentativa atual. **Abrir pasta de registros** abre os arquivos de registro, que não ocultam nenhum dado |
| **Iniciar captura HCI** | Grava o tráfego Bluetooth (consulte [Verificar o fluxo de mídia](advanced#verify-stream)) |
| **Copiar diagnóstico** | Um resumo para um relatório de bug: versão, sistema operacional, adaptador, dispositivo de áudio, fluxo, avisos e o registro recente |

**Ocultar endereços Bluetooth** (ativado por padrão) substitui os endereços e os nomes dos dispositivos por `<addr-1>`, `<device-1>` e assim por diante. Essa opção também oculta números de série USB, caminhos de arquivo e sua conta do Windows. Os relatórios de falha e os textos de erro copiados têm os dados ocultados da mesma forma.

#### Relatar um problema {#report-a-problem}

1. Em **Registro detalhado**, escolha **Detalhado (debug)** ou **Tudo (trace, 1 hora)**.
2. Reproduza o problema.
3. Em **Pacote de diagnóstico**, clique em **Salvar…** e escolha se quer incluir as capturas HCI. O BlueCaster salva um único `.zip` com os registros, relatórios de falha, informações do sistema, configurações (nunca as chaves de conexão) e o gravador contínuo de HCI.
4. Clique em **Relatar no GitHub** para abrir um novo relatório de bug, já preenchido com as informações de diagnóstico. Arraste o pacote para o relatório.

- O registro detalhado fica ativado por 24 horas, mesmo após reinicializações, e depois é desativado automaticamente.
- Os pacotes são salvos em `logs\bundles\` dentro da pasta de configurações. Os 3 mais recentes são mantidos.

{: .note }
Deixe as capturas HCI desativadas, a menos que alguém tenha pedido. As capturas HCI mantêm os endereços Bluetooth e os nomes dos dispositivos, mas não as chaves de pareamento.

#### Sempre gravado {#always-recorded}

O BlueCaster também grava alguns dados o tempo todo, para que um problema que aconteceu só uma vez ainda possa ser investigado:

- **Gravador contínuo de HCI**: os últimos minutos de tráfego Bluetooth, sem as chaves de pareamento, salvos em `logs\hci\` quando uma transmissão falha ou uma conexão cai. Os 10 arquivos mais recentes são mantidos.
- **Relatórios de falha**: um minidump e um arquivo de texto em `logs\crash\`. Os 5 mais recentes de cada programa são mantidos.
- **Registros**: o registro de um dia normal ocupa bem menos de 1 MB, e 7 dias são mantidos. Com o registro detalhado, o arquivo de um dia guarda no máximo 100 MB de linhas de debug.

### Adaptadores

A tela Adaptadores mostra seus adaptadores Bluetooth USB e configura o driver e o firmware de cada um.

#### Lista de adaptadores {#adapter-list}

- Cada adaptador mostra o chip, o endereço, o ID USB, a versão do Bluetooth, o **Driver** e o **Firmware**. A lista é atualizada quando você conecta ou desconecta um adaptador.
- **Driver** mostra **Driver original** (o que o Windows ou o fabricante instalou) ou **WinUSB** (o que o BlueCaster usa).
- A maioria dos adaptadores mostra o endereço e a versão do Bluetooth depois de serem usados pelo Bluetooth do Windows ou pelo BlueCaster. Os adaptadores Realtek mostram o endereço desde o início.

#### Driver e firmware {#adapter-driver-firmware}

- **Substituir pelo driver WinUSB** / **Restaurar driver original** (consulte [Instalação](setup#winusb)). O Windows pede permissão de administrador a cada vez.
- A restauração também copia para o Windows os pareamentos mais recentes do BlueCaster, para os dispositivos que o Windows tinha pareado por este adaptador. Assim, esses dispositivos se conectam no Windows sem precisar parear de novo.
- **Chip Bluetooth** tem **Baixar firmware**, **Abrir página de download** e **Abrir pasta de firmware** (consulte [Firmware](setup#firmware)). Adaptadores de outros fabricantes mostram de onde vem o firmware, como **Do driver da MediaTek** ou **Desnecessário**.
- Um adaptador Realtek cujo firmware vem do driver da Realtek para Windows mostra **Usar firmware personalizado**. **Usar firmware do driver** volta ao firmware do driver.
- Quando o firmware vem do driver do fabricante para Windows, o campo **Firmware** mostra o nome do arquivo e a versão do driver.

{: .note }
**Limitação:** a restauração não copia as chaves LE para o Windows. Um dispositivo que o Windows usa por LE (LE Audio) precisa ser pareado de novo no Windows. O modo de desenvolvedor pode tentar copiar as chaves LE (consulte [Depuração](advanced#developer-debug)).

#### Adaptadores que o BlueCaster não pode usar {#unsupported-adapters}

Um adaptador que o BlueCaster não pode usar (alguns modelos MediaTek e Qualcomm) mantém o driver atual. Os botões de WinUSB e de firmware desse adaptador ficam desativados. Com **Ferramentas do chip e adaptadores incompatíveis** ativado em **Ferramentas > Escolher ferramentas**, você pode atribuir o WinUSB mesmo assim e ler os dados do chip para um relatório (consulte [Chip](advanced#developer-chip)).

#### Bluetooth e Wi-Fi {#adapter-bluetooth-wifi}

- **Evitar canais Wi-Fi**, na guia **Rádio**: Automático, Desativado ou Manual (consulte [Evitar canais Wi-Fi](#avoid-wifi)).
- Abaixo disso, a guia **Rádio** mostra o mesmo mapa de canais de **Diagnóstico > Rádio** (consulte [A guia Rádio](advanced#radio-tab)).
- **Pilha Bluetooth**: o estado do Bluetooth e o botão **Reiniciar Bluetooth**.

#### Dois adaptadores {#two-adapters}

- Quando dois adaptadores estão com o WinUSB, cada cartão mostra **Usar este adaptador**. O Bluetooth então reinicia nesse adaptador, e uma transmissão ativa se reconecta.
- **Escolher automaticamente** volta ao primeiro adaptador encontrado.
- O adaptador em uso aparece marcado como **Em uso**. Um adaptador escolhido que ainda não está em uso, por exemplo porque outro programa o está usando, aparece marcado como **Escolhido**.

### Configurações

| Guia | Configurações |
|:------|:--------------|
| Geral | Aparência: Idioma, tema (Sistema / Claro / Escuro)<br>Inicialização: **Iniciar com o Windows** e **Iniciar na área de notificação** (consulte [Iniciar com o Windows](#autostart)), **Minimizar para a área de notificação** e **Abrir a janela da área de notificação a partir de** (consulte [Ícone e janela da área de notificação](#tray))<br>Notificações: **Notificar quando um dispositivo se conectar** (ativado por padrão); **Notificar quando a bateria estiver fraca**: **Abaixo de 20%** (o padrão), **Abaixo de 10%**, **Abaixo de 5%** ou **Nunca**, uma vez por conexão |
| Atalhos | Atalhos para **Conectar ou desconectar**, **Mudar para o próximo dispositivo**, **Silenciar ou reativar o microfone** e **Redefinir atraso de áudio** (consulte [Atraso que aumenta](#growing-delay)). Em **Controle de ruído** há um atalho para cada modo dos fones com controle de ruído, além de **Próximo modo** e **Desativado**. Pressione o atalho de um modo uma vez para ativar esse modo e de novo para desativar o controle de ruído. **Próximo modo** muda para o próximo modo compatível com os fones. Esses atalhos aparecem no modo de desenvolvedor ou quando os fones conectados oferecem controle de ruído. Para definir um atalho, selecione o botão dele e pressione as teclas: Ctrl, Alt, Shift ou Win com uma letra, um número, F1 a F24, Espaço, uma tecla de seta, Insert, Delete, Home, End, Page Up, Page Down ou uma tecla do teclado numérico, exceto Enter. Os números e a tecla decimal do teclado numérico só funcionam com o Num Lock ativado. Os atalhos funcionam em todos os aplicativos, inclusive em jogos. Se outro aplicativo já usa um atalho, a linha desse atalho avisa. |
| Atualizações | **Verificar atualizações**, **Verificar atualizações na inicialização**, **Incluir versões preliminares na busca por atualizações**, **Atualizar agora** (consulte [Atualizações](#updates)) |
| Avançado | **Modo de desenvolvedor** (consulte [Recursos avançados e modo de desenvolvedor](advanced#developer-mode)), **Abrir pasta de configurações**, **Executar configuração**, **Fazer backup**, **Restaurar**, **Redefinir todas as configurações** |

**Sair do BlueCaster** fica na parte inferior de todas as guias. A tela **Sobre** mostra a versão, as licenças e a caixa de diálogo dos cabos de áudio virtuais.

### Configuração inicial

O **Assistente de configuração** abre na primeira inicialização, até você concluí-lo ou ignorá-lo uma vez. **Configurações > Avançado > Executar configuração** abre o assistente de novo. Consulte [Instalação](setup#first-run).

1. Escolha o adaptador, o driver e o firmware. Os dispositivos que o Windows pareou por esse adaptador aparecem primeiro, porque esses dispositivos deixam de funcionar no Windows.
2. Encontre seus dispositivos de áudio. **Conectar** salva um dispositivo com as melhores configurações para ele e o conecta. **Importar pareamentos do Windows** assume os dispositivos que o Windows pareou (consulte [Importar pareamentos do Windows](#import-pairings)). **Avançar** funciona mesmo sem um dispositivo.
3. Defina as **Configurações gerais**: tema, **Iniciar com o Windows** e **Iniciar na área de notificação** (as duas vêm ativadas na primeira configuração), notificações e **Verificar atualizações na inicialização**.

## Ícone e janela da área de notificação {#tray}

O BlueCaster continua em execução na área de notificação, com ou sem a janela aberta.

- **Clique com o botão esquerdo** no ícone da área de notificação para abrir a janela da área de notificação: o dispositivo e o estado dele, **Conectar** / **Desconectar**, o volume, o seletor de dispositivos, o codec, a qualidade da conexão e **Abrir BlueCaster**. Pressione Esc ou clique fora dela para ocultá-la.
- **Clique com o botão direito** para abrir o menu: **Abrir BlueCaster**, os 10 primeiros dispositivos (clique em um para conectá-lo), os modos de **Controle de ruído** enquanto transmite para fones com controle de ruído, **Desconectar** e **Sair**.
- No modo de desenvolvedor, ative **Desenvolvedor > Recursos > Mostrar o nível de bateria no ícone da área de notificação** para mostrar em número o nível de bateria do dispositivo que recebe a transmissão. Se o dispositivo não informar o nível de bateria, o ícone do BlueCaster continua.

### Onde a janela da área de notificação abre {#flyout-position}

**Configurações > Geral > Abrir a janela da área de notificação a partir de**:

| Opção | O ícone da área de notificação abre | A janela da área de notificação |
|:------|:------------------------------------|:--------------------------------|
| **Ícone da área de notificação** (padrão) | A janela da área de notificação | Abre a partir do ícone da área de notificação |
| **Configurações rápidas (botão de volume)** (Windows 11) | A janela principal | Abre junto com as Configurações rápidas, sobre os painéis delas, e fecha junto com elas |
| **Nenhum local** | A janela principal | Não abre |

### Minimizar e fechar {#tray-minimize}

- Com **Configurações > Geral > Minimizar para a área de notificação** ativado (o padrão), minimizar ou fechar a janela apenas a oculta na área de notificação. A transmissão continua.
- Com a opção desativada, a janela é minimizada para a barra de tarefas, e fechá-la encerra o BlueCaster.
- **Sair** no menu da área de notificação, ou **Configurações > Sair do BlueCaster**, interrompe a transmissão, libera o adaptador e fecha o BlueCaster completamente.

## Iniciar com o Windows {#autostart}

**Configurações > Geral > Iniciar com o Windows** inicia o BlueCaster quando você entra no Windows.

- Com **Iniciar na área de notificação** ativado, só o ícone da área de notificação aparece.
- Com **Iniciar na área de notificação** desativado (o padrão), a janela principal é aberta.

## Pasta de configurações {#settings-folder}

O BlueCaster guarda as configurações, os dispositivos salvos, os pareamentos e os registros em `%AppData%\BlueCaster` (**Configurações > Avançado > Abrir pasta de configurações**). Para usar outra pasta, como uma compartilhada por várias instalações do Windows no mesmo PC:

1. Saia do BlueCaster (**Configurações > Sair do BlueCaster**).
2. Para manter as configurações atuais, copie todo o conteúdo de `%AppData%\BlueCaster` para a nova pasta.
3. Abra **Editar as variáveis de ambiente para sua conta** pelo menu Iniciar. Adicione uma variável chamada `BLUECASTER_CONFIG_DIR` e use a pasta como valor, por exemplo `D:\BlueCaster`.
4. Saia da conta, entre de novo e inicie o BlueCaster.

- Em cada instalação, digite o caminho como essa instalação o enxerga: as letras de unidade podem ser diferentes.
- Instalações que usam o mesmo adaptador Bluetooth também compartilham os pareamentos.

{: .warning }
Não execute o BlueCaster em duas instalações com a mesma pasta ao mesmo tempo.

## Backup, restauração e redefinição {#backup}

**Configurações > Avançado > Backup** salva suas configurações, perfis, dispositivos salvos e arquivos de firmware em um único arquivo .zip.

- **Fazer backup** pergunta onde salvar o arquivo. Ative **Incluir pareamentos** para guardar também os pareamentos dos seus fones. As chaves de pareamento continuam criptografadas, então só a mesma conta do Windows pode restaurá-las.
- **Restaurar** abre um backup e mostra quando ele foi criado. A restauração substitui suas configurações e dispositivos salvos atuais e, se o backup tiver pareamentos, também os pareamentos. Os pareamentos que não estão no backup são mantidos. Não é possível restaurar um backup de uma versão mais recente do BlueCaster.
- **Redefinir todas as configurações** remove suas configurações, perfis, dispositivos salvos e pareamentos. Será necessário parear seus fones novamente. Os arquivos de firmware, os logs e o driver do adaptador são mantidos. **Fazer backup antes** salva um backup antes da redefinição.

A transmissão é interrompida durante uma restauração ou redefinição, e o BlueCaster é reiniciado automaticamente. Os logs não fazem parte do backup.

## Modo CLI {#cli-mode}

`bluecaster-core.exe --cli` transmite a partir de um console, usando o mesmo núcleo que a janela.

- Saia do BlueCaster antes (área de notificação > **Sair**), porque só um programa pode usar o adaptador por vez.
- A CLI não lê as configurações dos dispositivos salvos. Você passa tudo como opções.
- Para ver todas as opções, inclusive as de teste, consulte [Todas as opções](advanced#all-options).

### Básico

```bash
# Selecionar automaticamente o melhor codec
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF
```

Ctrl+C interrompe a transmissão. A CLI mostra o estado, o codec e a taxa de bits e, no final, os pacotes enviados e descartados.

### Seleção de codec

```bash
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ldac      # LDAC
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptxhd    # aptX HD
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptxll    # aptX Low Latency
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptx      # aptX
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aac       # AAC
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c sbc       # SBC
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c lhdcv5    # LHDC V5
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c opus      # Opus (48 kHz, 256 kbps)
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c opus05    # Opus 05 do PipeWire (para receptores PipeWire)
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ssc       # SSC, o codec da Samsung para os Galaxy Buds
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptxad    # aptX Adaptive (48 kHz; --rate 96000 para 96 kHz)
```

`-c auto` (o padrão) usa a ordem da seleção automática. Se os fones não oferecerem o codec pedido, a CLI para com um erro. Adicione `--fallback` para usar o melhor codec que os fones oferecem, como o aplicativo faz.

### Qualidade

```bash
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ldac -q hq   # Alta, 990 kbps (padrão)
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ldac -q sq   # Média, 660 kbps
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ldac -q mq   # Baixa, 330 kbps

# LHDC V5: hq 1000 / mhq 900 / sq 500 / mq 400 kbps
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c lhdcv5 -q sq   # Média, 500 kbps

# aptX Adaptive: hq 427 / ll 265 kbps
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptxad -q ll   # Baixa latência
```

Os outros codecs não têm configuração de qualidade. Um codec sem o nível escolhido usa `hq`.

### ABR (taxa de bits adaptativa) {#abr}

O ABR reduz a taxa de bits quando a conexão Bluetooth fica instável e a aumenta quando as condições melhoram. Na janela, o ABR fica nas configurações de cada codec. No modo CLI, adicione `-a`.

| Codec | O que o ABR faz |
|:------|:----------------|
| LDAC | Alterna entre os modos de qualidade |
| LHDC V5 | Fica entre 160 e 400 kbps. Cai para o nível mais baixo assim que a conexão tem dificuldade e depois sobe um nível a cada 5 s |
| aptX Adaptive | Alterna entre seus níveis dentro de Alta (consulte [aptX Adaptive](#aptx-adaptive)) |
| SBC, SBC XQ | Reduz o bitpool em 2 e aumenta em 1 a cada segundo |

Com SBC, SBC XQ, LHDC V5 e aptX Adaptive, um dispositivo que funciona bem um nível abaixo fica nesse nível. Depois de 10 s, o ABR tenta de novo o nível que precisou abandonar. A espera dobra a cada vez, até 2 minutos.

### Descoberta de dispositivos

Coloque os fones de ouvido em modo de pareamento antes.

```bash
# Dispositivos próximos, encontrados com o adaptador USB (10 segundos; --scan 20 para mais tempo)
bluecaster-core.exe --cli --scan
```

## Modos de captura {#capture-modes}

O modo de captura define qual áudio chega aos fones de ouvido. Escolha o modo como **Fonte de saída** em **Dispositivos de áudio**:

| Modo | O que grava |
|:-----|:------------|
| Padrão do Windows | O que o dispositivo de saída padrão do Windows reproduz: todos os aplicativos mixados |
| Dispositivo virtual | O que os aplicativos reproduzem no dispositivo selecionado (por exemplo, VB-CABLE) |
| Um dispositivo de som | O que um dispositivo de saída reproduz (alto-falantes, um headset USB, uma TV, ...) |
| Aplicativo | Apenas o que um aplicativo reproduz. Requer o Windows 11 ou o Windows 10 versão 2004 (build 19041) ou posterior |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    apps["Aplicativos"] --> out["Dispositivo de saída<br>(alto-falantes, TV HDMI, ...)"]
    apps --> virt["Dispositivo virtual<br>(VB-CABLE, ...)"]
    out --> there["Também toca ali"]
    out -.->|"Padrão do Windows /<br>um dispositivo de som"| bc["BlueCaster"]
    virt -.->|"Dispositivo virtual"| bc
    apps -.->|"Aplicativo:<br>um único aplicativo"| bc
    bc --> hp["Fones de ouvido Bluetooth"]
```

{: .note }
Capturar o **Padrão do Windows** copia o áudio, então o áudio também toca no dispositivo de saída padrão. Para ouvir apenas nos fones Bluetooth, use um dispositivo virtual como o VB-CABLE.

### Saída padrão do Windows durante a conexão {#default-output-while-connected}

Com um dispositivo virtual ou um dispositivo de som, o BlueCaster torna o dispositivo selecionado a saída padrão do Windows durante a transmissão. Assim, os aplicativos reproduzem nele sem que você precise mudar as configurações do Windows.

- Quando a transmissão para, o BlueCaster volta para o dispositivo padrão anterior.
- O BlueCaster não muda o dispositivo de comunicação padrão (usado por aplicativos de chamada).
- Alguns aplicativos continuam reproduzindo no dispositivo anterior até serem reiniciados.
- Se o BlueCaster fechar inesperadamente, volte o dispositivo padrão nas configurações de Som do Windows.

### Cabos virtuais {#virtual-cables}

O **Hi-Fi Cable** da VB-Audio é o recomendado para o som, porque é o que adiciona menos atraso. Ele aparece como *HiFi-Cable & ASIO-Bridge* na [página da VB-Audio](https://vb-audio.com/Cable/). O **VB-CABLE** é o recomendado para o microfone dos fones de ouvido.

- Enquanto faltar um dos cabos, **Dispositivos de áudio** e a configuração inicial mostram um aviso. O link **Saiba mais** do aviso lista os dois cabos.
- **Instalar**, no VB-CABLE, baixa o pacote do VB-CABLE da VB-Audio (1,3 MB) e o instala sem modificações. Se o cabo não aparecer, reinicie o Windows.
- **Baixar**, no Hi-Fi Cable, abre a página da VB-Audio. O Hi-Fi Cable vem com o ASIO Bridge.
- Um cabo instalado mostra **Desinstalar**. Se o cabo continuar na lista depois disso, reinicie o Windows.

{: .note }
Os dois cabos são donationware da VB-Audio ([vb-cable.com](https://vb-cable.com/)), e as doações vão para a VB-Audio. Em empresas e outras organizações, a VB-Audio pede uma licença por instalação ([licenciamento](https://vb-audio.com/Services/licensing.htm)).

### Dispositivos de som {#sound-devices}

Uma saída que você não usa, como o áudio HDMI de um monitor, pode substituir um cabo virtual.

- O BlueCaster grava o que o dispositivo escolhido reproduz e torna esse dispositivo a saída padrão do Windows durante a transmissão.
- Se o dispositivo não estiver disponível quando o BlueCaster se conectar (desconectado ou desativado), o BlueCaster envia o **Padrão do Windows** no lugar, e o status da conexão informa isso.

{: .note }
Com a taxa de amostragem em Automático, o BlueCaster pede 48 kHz ao Windows (ou outra taxa que os fones anunciam), e o Windows faz a reamostragem. Não é preciso mudar o **Formato Padrão** nas configurações de Som do Windows. Para usar LDAC em 96 kHz, escolha 96 kHz nas configurações do codec.

### Modo exclusivo {#exclusive-mode}

Um aplicativo que reproduz em modo exclusivo ("WASAPI Exclusive") ignora o mixer do Windows, então o BlueCaster não consegue gravar esse áudio a partir do dispositivo.

- Com um cabo virtual, o BlueCaster captura o lado de gravação do cabo (*CABLE Output*) no lugar e volta ao normal quando o aplicativo libera o cabo.
- A maioria dos dispositivos de som não tem lado de gravação. Os fones não recebem áudio enquanto o aplicativo ocupa o dispositivo, e a tela Início informa isso.

Para evitar isso, mude o aplicativo para o modo compartilhado ou:

1. Abra **Painel de Controle > Som**.
2. Na guia **Reprodução**, selecione o dispositivo e clique em **Propriedades**.
3. Na guia **Avançado**, desmarque **Permitir que aplicativos assumam controle exclusivo deste dispositivo**.

### Modo aplicativo {#application-mode}

O modo aplicativo envia o áudio de um único aplicativo, por exemplo um player de música, um navegador ou um aplicativo de efeitos.

1. Em **Dispositivos de áudio**, abra a lista **Fonte de saída**. Em Aplicativo, a lista mostra os aplicativos que estão reproduzindo áudio no momento.
2. Se o seu aplicativo não aparecer, inicie a reprodução nele e clique em **Atualizar**.
3. Escolha o aplicativo.

- Os processos filhos do aplicativo são incluídos, então navegadores também funcionam.
- O aplicativo não precisa estar em execução. O BlueCaster começa a enviar o áudio assim que o aplicativo inicia e volta a capturá-lo depois que o aplicativo reinicia.
- O aplicativo também continua tocando no próprio dispositivo de saída. Para ouvir apenas nos fones, silencie esse dispositivo de saída. Isso não afeta o que o BlueCaster captura.
- O controle deslizante do aplicativo no Mixer de volume do Windows muda o nível enviado aos fones. O volume principal e as teclas de volume não mudam esse nível (com a **Sincronização de volume do Windows**, eles mudam o volume dos fones).
- No Windows 10 anterior à versão 2004, a conexão mostra um erro pedindo que você escolha outra fonte de saída.

{: .warning }
Não silencie o aplicativo no Mixer de volume do Windows, ou os fones também vão receber silêncio.

### Volume {#volume}

Durante a transmissão, o controle deslizante **Volume** na tela Início e na janela da área de notificação ajusta o volume nos próprios fones de ouvido. Assim, o áudio mantém a resolução total.

- O controle deslizante requer o volume absoluto do AVRCP nos fones. Sem ele, o controle fica desativado.
- No volume 0, o BlueCaster envia silêncio, porque muitos fones ainda tocam baixinho no volume mínimo.
- O controle deslizante acompanha os botões de volume e os controles por toque dos próprios fones.
- O volume de cada dispositivo é salvo e restaurado quando o dispositivo se conecta.

#### Sincronização de volume do Windows {#windows-volume-sync}

A **Sincronização de volume do Windows** (em **Dispositivos de áudio**; ativada por padrão) vincula um volume do Windows ao volume dos fones durante a transmissão:

| Fonte de saída | Volume sincronizado |
|:---------------|:--------------------|
| **Padrão do Windows**, um aplicativo | O dispositivo de saída padrão |
| Um dispositivo virtual, um dispositivo de som | O dispositivo selecionado |

- Os botões dos fones, o controle deslizante **Volume** e o volume sincronizado do Windows se movem juntos.
- O áudio é reduzido uma única vez, nos fones.
- Se o volume sincronizado também alterar o áudio capturado, o volume é aplicado duas vezes. Nesse caso, desative a sincronização (consulte [Aplicativos de efeitos para todo o sistema](#effects-apps)).
- O mudo não é sincronizado: silenciar o dispositivo de saída deixa o PC em silêncio, mas não silencia os fones.
- Para ver o novo volume na tela quando você o ajusta nos fones, ative **Mostrar o indicador de volume do Windows ao ajustar o volume no dispositivo de áudio**. O BlueCaster envia ao Windows a tecla de volume correspondente (aumentar ou diminuir). O indicador só aparece quando o dispositivo sincronizado é o dispositivo de saída padrão do Windows. Outros programas que reagem às teclas de volume também recebem essas teclas.

### Botões dos fones de ouvido {#headphone-buttons}

Os botões de reproduzir/pausar, próxima, anterior e parar dos fones controlam a reprodução no PC durante a transmissão. O BlueCaster repassa esses botões ao Windows como teclas de mídia, que vão para o aplicativo exibido nos controles de mídia do Windows.

- Reproduzir e pausar funcionam como a tecla Reproduzir/Pausar do Windows.
- Avançar e retroceder não têm tecla de mídia no Windows e são ignorados.
- Para desativar os botões, por exemplo se outro programa também responde às teclas de mídia, use **Dispositivos de áudio > Controlar a reprodução pelos botões do dispositivo de áudio**.
- Os botões requerem o AVRCP, que quase todos os fones têm.

### Aplicativos de efeitos para todo o sistema {#effects-apps}

Um aplicativo de efeitos para todo o sistema (um equalizador, um aprimorador de som, um aplicativo de som surround virtual, ...) costuma instalar o próprio dispositivo de saída virtual. A fonte de saída define se os fones recebem os efeitos:

| Configuração | O que chega aos fones |
|:-------------|:----------------------|
| Dispositivo virtual: o dispositivo virtual do próprio aplicativo de efeitos | O áudio **antes** dos efeitos |
| Aplicativo: o aplicativo de efeitos | O áudio **depois** dos efeitos (recomendado) |
| Dispositivo virtual: o dispositivo de saída do aplicativo de efeitos (por exemplo, VB-CABLE definido como saída dele) | O áudio depois dos efeitos (para versões do Windows sem o modo aplicativo) |

- No modo aplicativo, o dispositivo de saída do aplicativo de efeitos serve apenas como destino. Para manter o PC em silêncio, escolha uma saída que ninguém escuta (por exemplo, o áudio HDMI de um monitor) ou silencie esse dispositivo. O dispositivo precisa estar ativado e conectado.
- Se o dispositivo virtual do aplicativo de efeitos for a saída padrão do Windows, o volume desse dispositivo também reduz o que o aplicativo de efeitos recebe. Desative a **Sincronização de volume do Windows** e use o volume dos fones.

#### Por que o BlueCaster não tem um dispositivo de saída virtual próprio {#no-virtual-device}

Para listar fones Bluetooth como dispositivo de saída do Windows, seria necessário um driver de áudio em modo kernel. Um bug em um driver desse tipo pode travar o Windows. Além disso, o Windows só carrega drivers assinados pela Microsoft, e essa assinatura exige uma conta empresarial e um certificado caro. O modo aplicativo, ou um dispositivo virtual gratuito como o VB-CABLE, atende ao mesmo uso.

## Comparação de codecs

| Codec | Ideal para | Desvantagem |
|:------|:-----------|:------------|
| LHDC V5 | Maior taxa de bits e taxa de amostragem (até 1000 kbps, 192 kHz) | Poucos dispositivos; precisa de uma conexão estável |
| LDAC (HQ) | Maior qualidade de áudio em muitos dispositivos Sony e voltados para Android | Latência maior; precisa de uma conexão estável |
| LDAC (ABR) | Qualidade + estabilidade | A taxa de bits varia com a conexão |
| aptX Adaptive | Alta qualidade com um modo de baixa latência, em dispositivos com chip Qualcomm | A taxa de bits varia com a conexão |
| Opus | Eficiente, boa qualidade em 256 kbps | Poucos receptores (Opus A2DP do Android, PipeWire) |
| aptX HD | Alta qualidade, mais dispositivos compatíveis | 576 kbps fixos |
| aptX | Maior compatibilidade entre dispositivos aptX | 16 bits, 352/384 kbps |
| aptX LL | Jogos, vídeo (baixa latência) | Qualidade de áudio menor (16 bits) |
| AAC | Dispositivos Apple, boa eficiência | Qualidade moderada |
| SBC XQ | Muito melhor que o SBC em qualquer dispositivo cujo SBC permita | Requer canal duplo e bitpool ≥ 29; ~385-552 kbps |
| SBC | Máxima compatibilidade | Menor qualidade de áudio |

## Família aptX e aptX Adaptive {#aptx-compatibility}

O BlueCaster codifica três codecs aptX com a [libopenaptx](https://github.com/pali/libopenaptx). Para o aptX Adaptive, o BlueCaster usa o codificador do [AKS-Logic/aptx-adaptive-linux](https://github.com/AKS-Logic/aptx-adaptive-linux) (consulte [Codificador aptX Adaptive](advanced#aptx-adaptive-encoder)).

{: .warning }
**aptX HD e aptX Low Latency** passam nos testes de ida e volta de codificação/decodificação, mas ainda não foram verificados com fones reais.

{: .note }
**Só precisa do aptX clássico?** O Windows 10 já suporta o aptX clássico na pilha Bluetooth integrada, então o BlueCaster não é necessário para isso.

| Codec | Vendor ID / Codec ID | Cabeçalho RTP | Status |
|:------|:---------------------|:--------------|:-------|
| aptX Adaptive | 0x000000D7 / 0x00AD | Sim | Compatível (265-427 kbps, 48 / 96 kHz, 24 bits) |
| aptX HD | 0x000000D7 / 0x0024 | Sim | Compatível (576 kbps, entrada de 24 bits) |
| aptX | 0x0000004F / 0x0001 | Não | Compatível (352/384 kbps em 44,1/48 kHz) |
| aptX Low Latency | 0x0000000A ou 0x000000D7 / 0x0002 | Não | Compatível (352 kbps) |

### aptX Adaptive {#aptx-adaptive}

{: .note }
O aptX Adaptive foi confirmado com fones reais em 48 kHz e 96 kHz ([#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86)). [Relatos são bem-vindos](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11).

- **Formato**: 48 kHz estéreo, 24 bits. O modo Automático transmite em 48 kHz.
- **96 kHz**: apenas em Alta, quando você escolhe essa taxa nas configurações do codec (CLI `--rate 96000`). As configurações só oferecem 96 kHz para fones que anunciam essa taxa (aptX Adaptive R2).
- **Fones de ouvido**: receptores R1 (por exemplo, B&W Px7 S2e) e receptores R2.
- **Sem som**: se os fones conectam, mas ficam sem som, ative **Sincronizado pela fonte** nas configurações do codec (consulte [Sincronizado pela fonte](advanced#aptx-adaptive-source-timed)).

| Qualidade (**...** / `-q`) | Receptores R1 | Receptores R2 | Pacotes |
|:---------------------------|:--------------|:--------------|:--------|
| Alta (`hq`) | 427 kbps | 427 kbps | 12 ms, 656 bytes |
| Baixa latência (`ll`) | 265 kbps | 270 kbps | 10 ms, 348 bytes |

O **ABR** desce um nível (para Standard e depois para Mobile: R1 364 / 318 kbps, R2 270 / 204 kbps) enquanto 3 ou mais pacotes aguardam envio e volta a subir após ~3 s sem acúmulo. O modo Baixa latência não tem ABR.

### Não existe "fallback" do aptX Adaptive para o aptX

Os fones anunciam cada codec separadamente, então o aptX Adaptive não pode recorrer ao aptX clássico dentro do próprio codec.

- **Os fones também anunciam o aptX clássico**: o modo Automático escolhe o aptX Adaptive, que tem prioridade maior. O aptX clássico é usado quando você o escolhe.
- **Os fones anunciam apenas o aptX Adaptive**: escolher o aptX faz o BlueCaster recorrer ao melhor codec que os fones oferecem, normalmente o próprio aptX Adaptive.

### Codec escolhido não oferecido {#codec-fallback}

| Onde | Comportamento |
|:-----|:--------------|
| Aplicativo (**Codecs**, Automático desativado) | Conecta com o primeiro codec na ordem do dispositivo que os fones oferecem. O indicador do codec mostra brevemente qual codec está sendo usado no lugar e por quê |
| CLI (`-c <codec>`) | Para com um erro ("Device does not support ..."). Adicione `--fallback` para recorrer a outro codec como o aplicativo faz, ou use `-c auto` |

- Por exemplo, com o Opus escolhido e fones que oferecem aptX Adaptive, aptX, AAC e SBC, o BlueCaster usa o aptX Adaptive, não o aptX.
- Se você escolheu um cartão quando os fones não o ofereciam, o BlueCaster pede esse codec mesmo assim, sem recorrer a outro. Se os fones recusarem, a conexão é interrompida com um erro.

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    q{"Os fones oferecem<br>o codec escolhido?"}
    q -->|"Sim"| use["Conecta com ele"]
    q -->|"Não"| how{"Como o codec foi escolhido?"}
    how -->|"Aplicativo: cartão escolhido<br>quando era oferecido"| fb["Primeiro codec oferecido<br>na ordem do dispositivo, como<br>no Automático; o indicador<br>do codec mostra o motivo"]
    how -->|"Aplicativo: cartão escolhido<br>quando não era oferecido"| force["Pedido mesmo assim:<br>erro se for recusado"]
    how -->|"CLI: -c"| cli["Erro<br>(--fallback: como o aplicativo)"]
```

### Codec ausente enquanto os fones estão conectados a outro dispositivo {#sep-in-use}

Um codec pode estar ausente porque os fones também estão conectados a um celular ou a outro PC. Um codec que está transmitindo lá não pode ser usado até essa transmissão parar. Alguns fones só oferecem codecs de alta resolução enquanto há um único dispositivo conectado. Nesse caso, o erro informa que os endpoints estão em uso por outro dispositivo.

1. Desconecte os fones do celular ou do PC, ou desative a conexão dupla no aplicativo dos fones.
2. Conecte de novo.

- Um PC cujo Bluetooth integrado ainda está pareado com os fones também conta como outro dispositivo.
- Fones Sony como o WH-1000XM4 não oferecem LDAC enquanto **Conectar a 2 dispositivos simultaneamente** está ativado. Desative essa opção no aplicativo Sony Sound Connect. Alguns modelos, como o WH-1000XM6, suportam LDAC junto com multiponto.
- Fones de alguns fabricantes só oferecem um codec depois que você o ativa no app do fabricante, ou só enquanto estão conectados a um único dispositivo. Em fones Sony, Soundcore, Nothing, EarFun, Xiaomi, Technics, Audio-Technica, Edifier, Cambridge Audio, UGREEN, Baseus, realme e FiiO, **Início** mostra qual app verificar, acima dos cartões dos dispositivos.
- O aplicativo dos próprios fones precisa de uma conexão própria a partir do celular ou do Bluetooth integrado deste PC. Enquanto essa conexão está ativa, as trocas de codec podem demorar mais ou falhar. O [EncoDeck](works-with) usa a conexão do próprio BlueCaster no lugar.

### Taxa de amostragem

- aptX, aptX HD e aptX LL suportam apenas 44,1 kHz e 48 kHz.
- O BlueCaster escolhe uma taxa que os fones anunciam, e o Windows faz a reamostragem da captura. Não é preciso mudar as configurações de Som do Windows para o aptX.

### Verificar o que seus fones oferecem

Conecte os fones, abra **Diagnóstico** e digite `remote` no filtro do registro:

```
capability discovery complete (LDAC=false aptX HD=false aptX LL=false aptX=true aptX Adaptive=true SBC=true SBC XQ=true AAC=true LHDC V5=false Opus=false Opus 05=false SSC=false FastStream=false)
```

- `aptX=true`: o aptX clássico está disponível, mesmo que `aptX Adaptive=true` também apareça.
- `aptX Adaptive=true [not usable]`: os fones oferecem o aptX Adaptive sem 48 kHz estéreo, que o BlueCaster exige.
- `remote vendor codec ... - unsupported`: um codec proprietário que o BlueCaster não implementa.

{: .note }
Os arquivos de registro na pasta de configurações não ocultam nenhum dado. Revise o arquivo antes de anexá-lo a um relatório.

## Qualidade da conexão e AFH {#link-quality}

**Diagnóstico > Qualidade da conexão** mostra o que o BlueCaster envia durante a transmissão. A tela Início e a janela da área de notificação resumem essa informação como Boa, Regular ou Ruim, ou como PC ocupado quando a conexão está boa, mas o PC descartou áudio.

| Valor | Significado |
|:------|:------------|
| Pacotes descartados antes do envio | A conexão de rádio não deu conta |
| Áudio descartado na captura | O PC ficou para trás |
| **Sinal em relação ao ideal** | O RSSI em relação à faixa ideal da controladora: 0 = bom, negativo = fraco demais |
| AFH | Em quantos dos 79 canais Bluetooth a conexão faz o salto de frequência |

**Copiar diagnóstico** também conta as lacunas em que o Windows pulou áudio antes de o BlueCaster recebê-lo. Uma falha contada ali não é culpa da conexão.

### Evitar canais Wi-Fi {#avoid-wifi}

O Bluetooth evita canais ocupados automaticamente (AFH), mas só descobre o Wi-Fi a partir de erros. O BlueCaster também informa ao adaptador quais canais evitar. Defina isso em **Adaptadores > Rádio > Evitar canais Wi-Fi** ou com `--afh` no modo CLI:

| Configuração | Canais evitados |
|:-------------|:----------------|
| Automático (padrão) | Apenas o canal Wi-Fi de 2,4 GHz em que este PC está conectado, verificado de novo a cada 30 segundos. Nada em 5 GHz ou em conexão cabeada |
| Desativado | Nenhum: o AFH do próprio adaptador decide |
| Manual, por exemplo `6,11` | Estes canais Wi-Fi (1 a 14) |

- Para redes que o PC apenas detecta, o modo Automático depende do AFH do próprio adaptador. Evitar o canal de um vizinho tira 22 MHz dos saltos e pode piorar a conexão. Para evitar um canal desses mesmo assim, use Manual.
- Pelo menos 20 canais Bluetooth sempre continuam em uso.
- Se evitar canais ajuda ou não depende do seu ambiente. Para medir, use o [teste com receptor par](advanced#receiver).

## Latência {#latency}

O que você ouve fica atrasado em relação ao PC pela soma de vários atrasos. A maior parte está no dispositivo de áudio.

| Onde | Atraso |
|:-----|:-------|
| PC: mecanismo de áudio | Período de 10 ms |
| PC: codificador | Ciclos de 10 ms |
| PC: quadros do codec | Os quadros do AAC têm 21 ms; os pacotes LDAC, cerca de 5 ms |
| PC: fila de envio | Fica quase vazia em uma conexão boa |
| Dispositivo de áudio | Armazena a transmissão em buffer para cobrir falhas de rádio, mais ainda nas taxas de bits do LDAC e do LHDC V5. O mesmo acontece com um celular |

### Atraso informado e sincronia labial {#lip-sync}

- **Diagnóstico > Qualidade da conexão** mostra o atraso informado pelo dispositivo em **Atraso do dispositivo (informado)**. Um dispositivo sem Delay Reporting mostra um traço.
- O Android e o Bluetooth do próprio Windows atrasam o vídeo nesse valor. Com o BlueCaster, os aplicativos reproduzem em um cabo ou em outro dispositivo de saída que não conhece o atraso dos fones. Por isso, um player de vídeo mostra a imagem adiantada em relação ao som.
- Em um player de vídeo, defina o atraso de áudio (ou deslocamento de áudio) com o valor do atraso informado, ou teste valores até a sincronia labial ficar certa.
- Jogos não podem ser corrigidos assim. Uma taxa de bits menor permite que alguns dispositivos usem menos buffer: LDAC Média ou Baixa, aptX Adaptive LL, aptX LL.

### Atraso que aumenta {#growing-delay}

Alguns fones mantêm um atraso extra depois de uma conexão fraca, até se reconectarem.

- O BlueCaster descarta o áudio que não conseguiu chegar aos fones em 100 ms. Assim, o áudio atrasado causa uma falha curta em vez de um atraso permanente.
- Se uma conexão fraca perder grande parte do áudio, o BlueCaster reinicia a transmissão automaticamente quando a conexão se recupera. O som para por um instante, e depois os fones voltam com o atraso normal.
- O atraso também pode aumentar com uma boa conexão com o PC, por exemplo quando um fone está longe do outro. Para remover esse atraso, pressione o atalho definido em **Configurações > Atalhos > Redefinir atraso de áudio**.

### Limite da fila de envio {#send-queue-limit}

O modo de desenvolvedor pode mudar quanto tempo um pacote pode esperar antes de ser descartado (consulte [Limite da fila de envio](advanced#send-queue-limit)).

## Importar pareamentos do Windows {#import-pairings}

**Importar pareamentos do Windows**, na etapa de dispositivos da configuração inicial, assume os pareamentos que o Windows guardou para um adaptador antes de o adaptador mudar para o WinUSB. Assim, fones pareados com o Windows por esse adaptador se conectam ao BlueCaster sem precisar parear de novo.

- O botão aparece quando o Windows pareou um dispositivo por esse adaptador e o BlueCaster ainda não salvou esse dispositivo. A lista mostra esses dispositivos, todos marcados.
- O Windows pede permissão de administrador, porque só o sistema pode ler essas chaves.
- Os fones importados são salvos com os nomes que o Windows conhece, prontos para conectar. As chaves LE também são importadas, para o LE Audio.
- Um dispositivo para o qual o BlueCaster já tem uma chave mantém a própria chave.
- Dispositivos pareados pelo Windows normalmente não estão em modo de pareamento, então a busca não os mostra. A importação funciona sem o modo de pareamento.
- Pareamentos que o Windows fez com outro adaptador, como o Bluetooth integrado do PC, não funcionam, porque cada pareamento pertence a um adaptador.

As chaves de pareamento e os serviços que um dispositivo oferece ficam na etiqueta **Serviços** do dispositivo (consulte [Serviços e chaves de pareamento](advanced#shared-pairing)).

## LE Audio (experimental) {#le-audio}

O BlueCaster também pode transmitir para fones de ouvido LE Audio (LC3), com volume no headset, botões de mídia, os dois fones de um par e um modo de baixa latência para headsets de jogos.

{: .warning }
O LE Audio é **experimental**. Ele foi testado em um adaptador (MediaTek MT7925), com problemas conhecidos, e em um emulador Bluetooth. Use o áudio Bluetooth clássico para ouvir no dia a dia.

O que é necessário:

- Um adaptador Bluetooth USB com **Bluetooth 5.2 ou posterior que suporte canais isócronos (ISO)**, com o WinUSB. Um adaptador sem suporte a ISO mostra "adapter does not support LE Audio (no ISO buffers)".
- Fones de ouvido que suportem LE Audio. Em alguns, é preciso ativar o LE Audio no aplicativo dos fones antes.
- Fones vivo: o BlueCaster ativa uma vez o modo de jogo para procurar LE Audio. Se o LE Audio não aparecer, o BlueCaster restaura a configuração anterior do modo de jogo.

Como usar:

1. Busque dispositivos em **Dispositivos de áudio**. Dispositivos LE Audio têm a etiqueta **LE Audio**, e um par de fones aparece como **Conjunto LE Audio**: escolha qualquer um dos dois fones. Fones que também suportam o áudio clássico aparecem uma única vez.
2. Em **Codecs**, escolha **LC3** (o padrão) ou **LC3 LL**: quadros mais curtos, para headsets de jogos. Só é possível capturar dispositivos de som e dispositivos virtuais.
3. A **Fonte de entrada** também envia o microfone dos fones ao PC.
4. Em **Dispositivos de áudio**, **Trocar esquerdo e direito** inverte os canais. Para fones intra-auriculares, **Um fone em uso** define o que um fone reproduz enquanto o outro está no estojo: os dois canais mixados (o padrão), o canal esquerdo ou direito, ou o próprio lado.

Para fones que também suportam o áudio clássico, o cabeçalho do dispositivo na tela **Codecs** define como eles se conectam:

- **Ambos** (padrão): o primeiro cartão define se o dispositivo se conecta primeiro por Bluetooth clássico ou por LE Audio. Se não conseguir, o BlueCaster tenta a outra opção.
- **Clássico** ou **LE Audio**: o dispositivo se conecta só dessa forma. A tela Codecs mostra só os cartões dessa conexão.

Com um adaptador sem suporte a LE Audio, todos os dispositivos se conectam por Bluetooth clássico. Quando o BlueCaster já detectou isso, os dispositivos se conectam por Bluetooth clássico na hora, sem tentar o LE Audio antes.

Para a linha de comando, consulte [Opções de LE Audio](advanced#le-audio-cli).

## Atualizações {#updates}

O BlueCaster verifica se há novas versões no GitHub Releases no máximo uma vez por dia (**Configurações > Atualizações > Verificar atualizações na inicialização**). **Incluir versões preliminares na busca por atualizações** também oferece as versões beta.

- Uma nova versão mostra uma caixa de diálogo com as novidades, **Atualizar agora** e **Mais tarde**. **Mais tarde** mantém a atualização em Configurações até a próxima versão sair.
- **Atualizar agora** baixa a atualização assinada. Se houver um dispositivo de áudio conectado, o BlueCaster espera até o dispositivo se desconectar. Depois, o BlueCaster instala a nova versão e reinicia automaticamente.
- Uma cópia portátil mostra **Abrir página de download** no lugar.

## Solução de problemas

Para som que falha ou engasga, conexão que não funciona ou taxa de bits menor que a esperada, consulte **[Cortes e problemas de conexão](wireless)**.

### A janela informa que o núcleo não está em execução

| Mensagem | Solução |
|:--|:--|
| "Não foi possível iniciar o BlueCaster" | O núcleo está ausente ou não pôde ser iniciado. Reinstale o BlueCaster ou extraia o zip portátil de novo |
| "Versões incompatíveis" | A janela e o núcleo são de versões diferentes. Instale a versão mais recente |

### Falha ao atribuir ou restaurar o driver

- "A solicitação de administrador foi recusada": clique no botão de novo e permita a solicitação.
- "Falha ao alterar o driver": veja os detalhes em **Diagnóstico > Registro**.
- "O adaptador não voltou ao driver anterior": se o adaptador foi configurado com o Zadig, o Windows pode escolher o driver do Zadig de novo.
  1. No Gerenciador de Dispositivos, desinstale o adaptador com a opção "Tentar remover o driver deste dispositivo".
  2. Desconecte e reconecte o adaptador.
- "O driver foi restaurado, mas o Windows só pode usar um adaptador Bluetooth por vez": outro adaptador Bluetooth está em uso no Windows. Para usar este adaptador no lugar:
  1. Desative o outro adaptador no Gerenciador de Dispositivos.
  2. Desconecte e reconecte este adaptador.
- Um dispositivo não se conecta no Windows depois que o adaptador volta ao driver original: remova o dispositivo nas configurações do Windows e pareie de novo.

### O adaptador Bluetooth não responde {#adapter-no-answer}

Se o adaptador continuar sem responder após uma segunda tentativa, o BlueCaster mostra "O adaptador Bluetooth não está respondendo".

1. Desconecte o adaptador e conecte-o de novo.
2. Tente novamente ou clique em **Reiniciar Bluetooth**. Não é preciso reiniciar o BlueCaster.

### O Windows não consegue ler o adaptador Bluetooth {#adapter-hung}

Se o BlueCaster parar inesperadamente enquanto o adaptador está ocupado, o chip do adaptador pode travar. O Gerenciador de Dispositivos então mostra "Dispositivo USB Desconhecido (Falha na Solicitação do Descritor do Dispositivo)", e o BlueCaster mostra "O Windows não consegue ler o adaptador Bluetooth". O chip só se recupera quando fica sem energia:

- Um adaptador USB: desconecte-o e conecte-o de novo.
- Um adaptador integrado: mantenha **Shift** pressionado ao escolher **Desligar** e depois ligue o PC de novo. Uma reinicialização mantém o chip energizado.

### Problemas de pareamento após atualizar

Se você pareou os fones com uma versão mais antiga do BlueCaster e eles não se conectam mais:

1. Remova o pareamento do BlueCaster nos fones (consulte o manual dos fones).
2. Pareie de novo.

### Tempo limite de conexão {#connection-timeouts}

- Se uma tentativa de conexão atingir o tempo limite, basta tentar de novo, sem reiniciar o BlueCaster.
- Verifique se os fones estão ligados, ao alcance e não conectados a outro dispositivo.

#### Novas tentativas automáticas {#connection-retries}

Quando uma conexão falha, o BlueCaster tenta de novo até 3 vezes. Se os fones não reconhecerem mais o pareamento, o BlueCaster pareia de novo. O erro então informa o que aconteceu:

| Mensagem | Significado |
|:--|:--|
| O dispositivo não respondeu | Desligado, fora de alcance ou indisponível para conexão (um dispositivo novo precisa estar em modo de pareamento) |
| A conexão caiu imediatamente | Condições de rádio: tente novamente ou mude o adaptador ou o dispositivo de lugar |
| O dispositivo encerrou a conexão | O dispositivo não aceita conexão agora: está desligando, carregando ou conectado a outro dispositivo |
| Falha na autenticação, mesmo após parear de novo | Coloque o dispositivo em modo de pareamento ou remova a entrada dele da lista de pareamentos e tente novamente |

#### A primeira conexão {#first-connection}

A primeira conexão requer o modo de pareamento. Se ainda assim falhar, os fones podem continuar conectados a um celular ou a outro PC, possivelmente por LE Audio:

1. Desconecte os fones nesse aparelho.
2. Desative o LE Audio no aplicativo dos fones, se houver essa opção.
3. Coloque os fones em modo de pareamento e conecte de novo.

No registro, `signaling connection failed (0x66)` significa que os fones mantiveram a chave de um pareamento anterior, por exemplo com o Bluetooth do Windows. `(0x67)` significa que os fones estão ocupados com outro dispositivo.

#### Reconexão {#reconnecting}

- O BlueCaster reconecta automaticamente uma conexão perdida, com até 10 tentativas, e também depois que o PC sai do modo de suspensão.
- Ao entrar no Windows, o BlueCaster reconecta os fones que ainda estavam conectados quando o PC foi desligado ou reiniciado. Isso não acontece depois de **Desconectar** ou **Sair**.
- Para que o BlueCaster conecte os últimos fones usados sempre que for iniciado, inclusive depois de **Desconectar** ou **Sair**, ative **Dispositivos de áudio > Conectar ao último dispositivo usado ao iniciar**.
- Fones salvos que você liga enquanto nada está tocando se conectam automaticamente. Fones LE Audio também se conectam assim que pedem para se conectar ao PC. Fones que estão em uso com um celular continuam no celular.
- Desative **Dispositivos de áudio > Reconectar automaticamente** se você alterna os fones entre o PC e o celular desligando e ligando os fones. Com isso, o BlueCaster libera o adaptador depois de uma conexão perdida. Para reconectar, use **Conectar** na tela Início.
