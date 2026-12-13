---
title: Arquitetura
layout: default
parent: Início
nav_order: 4
---

# Arquitetura
{: .no_toc }

## Conteúdo
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Visão geral {#overview}

O BlueCaster leva codecs Bluetooth de alta qualidade ao Windows sem um driver de kernel.

- **Codecs**: LHDC V5, LDAC, aptX Adaptive, aptX HD, aptX Low Latency, aptX, Opus, AAC, SBC XQ e SBC, além de LC3 via LE Audio (experimental).
- **Pilha Bluetooth do próprio Windows**: para A2DP, oferece suporte apenas a SBC, aptX clássico e AAC (somente no Windows 11). O BlueCaster adiciona os demais.
- **Transporte**: **BTstack + WinUSB**. Tudo é executado no modo de usuário, então não é preciso assinar drivers.
- **Linguagem**: o BlueCaster 2.0 é escrito em Rust.
  - As bibliotecas em C que não podem ser substituídas (BTstack e os codificadores dos codecs) são compiladas a partir do código-fonte e chamadas por meio de pequenos crates FFI.
  - Todo o resto é Rust, incluindo o codificador SBC.

## Processos {#processes}

O BlueCaster funciona com até três programas:

| Programa | Quando é executado | O que faz |
|:--------|:-----|:-----|
| `bluecaster-core.exe` | Enquanto o BlueCaster está em execução (iniciado pela janela, pelo menu Iniciar ou por **Iniciar com o Windows**) | Bluetooth, captura e codificação do áudio, perfis e configurações, o ícone da área de notificação e o menu desse ícone, o servidor IPC. `--cli` executa o mesmo núcleo em um console |
| `bluecaster.exe` | Somente enquanto há uma janela aberta (é encerrado 3 minutos após o fechamento da última janela) | A janela principal e o janela da área de notificação (Rust, GPUI). Não guarda nenhum estado próprio |
| `bluecaster-driver.exe` | Por um breve momento, com direitos de administrador (UAC), para uma troca de driver ou uma importação de chaves | Atribui o WinUSB a um adaptador, restaura o driver anterior do adaptador ou lê as chaves de conexão que o Bluetooth do Windows guarda para um adaptador (`windows-keys`) e depois é encerrado |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TB
    ui["bluecaster.exe:<br>janela e painel da<br>área de notificação<br>(GPUI)"]
    src["Áudio do Windows:<br>loopback do sistema /<br>dispositivo virtual /<br>um aplicativo"]
    subgraph core["bluecaster-core.exe"]
        ctl["Menu da área de notificação /<br>servidor IPC / CLI (--cli)"] --> svc["Serviço do núcleo:<br>máquina de estados da conexão,<br>seleção de codec, perfis,<br>reconexão"]
        svc --> cap["Captura WASAPI"]
        cap -- PCM --> enc["Pipeline de codificação:<br>LDAC / família aptX / LHDC V5 /<br>Opus / AAC / SBC"]
        enc --> bt["BTstack:<br>HCI / L2CAP / AVDTP /<br>A2DP / AVRCP"]
    end
    ui <-->|"pipe nomeado<br>por usuário"| ctl
    src --> cap
    bt -->|"WinUSB (nusb)"| usb["Adaptador Bluetooth USB<br>(driver WinUSB)"]
    usb -. Bluetooth .-> hp["Fones de ouvido / alto-falantes"]
    usb -.-|SetupAPI| drv["bluecaster-driver.exe (elevado):<br>atribuir / restaurar WinUSB,<br>ler as chaves de conexão do Windows"]
```

- **O núcleo não é um serviço do Windows.**
  - O núcleo é um processo comum do usuário conectado, porque o loopback do WASAPI captura o áudio da sessão desse usuário.
  - Um mutex por sessão permite apenas uma instância. Se o núcleo for iniciado novamente, a janela é aberta.
- **A área de notificação pertence ao núcleo.**
  - O menu de contexto do ícone na área de notificação (abrir, os 10 primeiros dispositivos, desconectar, sair) abre instantaneamente, sem iniciar a janela.
  - Um clique com o botão esquerdo abre o painel ou a janela principal, conforme as Configurações.
- **A janela apenas exibe o estado.**
  - A janela recebe um instantâneo do estado do núcleo e, em seguida, cada alteração.
  - Fechar a janela, ou uma falha da janela, não interrompe o áudio.
  - Fechar a janela apenas a oculta, por isso reabri-la pela área de notificação é instantâneo.
- **A linha de comando usa o mesmo núcleo.** `bluecaster-core.exe --cli` executa o núcleo sem área de notificação nem IPC. O teste com o emulador usa esse modo.

## Transporte: BTstack + WinUSB {#transport-btstack--winusb}

O BlueCaster dispensa totalmente a pilha Bluetooth do Windows e se comunica diretamente com um adaptador Bluetooth USB.

- **WinUSB**: o driver USB genérico assinado pela Microsoft.
- **BTstack**: uma pilha Bluetooth com código-fonte disponível (licença não comercial). A BTstack implementa HCI, L2CAP, AVDTP e A2DP no modo de usuário.

**Vantagens**:
- Sem custo de assinatura de drivers
- Não exige o modo de assinatura de teste
- Não é preciso desativar a Inicialização Segura
- Todo o código é executado no modo de usuário (depuração mais fácil)

**Desvantagens**:
- Exige um adaptador Bluetooth USB dedicado (separado do Bluetooth integrado do Windows)
- Enquanto o adaptador usa o WinUSB, o Bluetooth do próprio Windows não pode usá-lo
- O adaptador USB encontra os dispositivos com uma busca (GAP inquiry), ou o usuário digita manualmente o endereço de um dispositivo

**Como funciona**:
1. O usuário atribui o WinUSB a um adaptador Bluetooth USB, no aplicativo (**Adaptadores > Substituir pelo driver WinUSB**, consulte [Atribuição do driver](#driver-assignment)) ou com o Zadig
2. O crate `hci-transport` abre o adaptador por meio do WinUSB com `nusb` e o conecta à BTstack como transporte HCI
3. A BTstack envia comandos HCI para inicializar o controlador Bluetooth
4. Em adaptadores Realtek, Intel e Broadcom, o BlueCaster carrega o firmware quando necessário
5. A BTstack estabelece uma conexão ACL e abre canais L2CAP (PSM 0x0019)
6. A sinalização AVDTP descobre os SEPs remotos e negocia os codecs
7. O áudio codificado é enviado como pacotes de mídia AVDTP via L2CAP

```mermaid
sequenceDiagram
    participant App as BlueCaster (BTstack)
    participant Ad as Adaptador USB
    participant Sink as Fones de ouvido
    App->>Ad: Abertura via WinUSB,<br>reset / inicialização HCI
    opt Realtek, Intel, Broadcom
        App->>Ad: Carregamento do firmware
    end
    App->>Sink: Conexão ACL
    Note over App,Sink: SSP Just Works na primeira conexão<br>(a chave de conexão é salva)
    App->>Sink: Canal L2CAP, PSM 0x0019<br>(sinalização AVDTP)
    App->>Sink: AVDTP DISCOVER / GET_CAPABILITIES
    Sink-->>App: Endpoints de transmissão e codecs
    App->>Sink: SET_CONFIGURATION<br>(codec selecionado), OPEN, START
    loop Durante a transmissão
        App->>Sink: Pacotes de mídia<br>AVDTP via L2CAP
    end
```

### Etapas de recuperação do USB {#usb-recovery-steps}

O transporte USB mantém as etapas de recuperação que os adaptadores reais exigiram na v1, para que a sessão seguinte encontre um controlador ocioso:

- Redefine os pipes de eventos e de ACL ao abrir o adaptador
- Tenta novamente uma leitura de eventos que falhou
- Aplica um tempo limite aos comandos HCI
- Envia HCI Reset ao fechar o adaptador, exceto para um controlador que ainda está no bootloader

## Estrutura dos crates {#crate-structure}

O código é um único workspace do Cargo (`Cargo.toml` na raiz do repositório) organizado em cinco camadas.

- Cada camada depende apenas das camadas abaixo dela.
- **Bibliotecas**: `app/src/crates/`.
- **Programas**: `app/src/core`, `app/src/ui` e `app/src/driver`.
- O crate `aptx-adaptive`, incluído no repositório, é uma dependência por caminho de `codec` e fica fora do workspace.
- Somente os crates `*-sys` e `win-sys` podem conter código `unsafe`. Todos os outros crates têm `#![forbid(unsafe_code)]`.

| Camada | Crate | O que faz |
|:------|:------|:-----|
| 1. FFI | `btstack-sys` | Compila a BTstack com `cc` (MSVC), declarações FFI escritas à mão e wrappers seguros, `btstack_config.h`. A BTstack só pode ser chamada na thread do seu loop de execução, o que o token `!Send` `Stack` garante |
| 1. FFI | `ldac-sys`, `openaptx-sys`, `fdkaac-sys`, `lhdcv5-sys`, `opus-sys`, `lc3-sys` | Compilam os codificadores em C e os expõem; um crate por biblioteca, para que cada licença fique separada |
| 1. FFI | `win-sys` | APIs do Win32 sem biblioteca Rust: MMCSS, o dispositivo de áudio padrão (IPolicyConfig), a API de WLAN (AFH), notificações de energia, a chave Run, as teclas de mídia, a DACL do pipe, a elevação, a atribuição do driver WinUSB (SetupAPI) e o Bluetooth do próprio Windows (rádios, dispositivos pareados e chaves de conexão) |
| 2. Componentes | `hci-transport` | HCI via USB ("H2") com `nusb`, e H4 via TCP para um controlador virtual (`tools/emu`) |
| 2. Componentes | `aptx-adaptive` | O codificador aptX Adaptive em Rust (incluído no repositório a partir de AKS-Logic/aptx-adaptive-linux, MIT) |
| 2. Componentes | `codec` | O trait `Encoder`, o codificador SBC (port em Rust do codificador do Bluedroid), wrappers seguros dos codificadores em C, a análise de Codec Information e a escolha do codec |
| 2. Componentes | `audio-capture` | Captura WASAPI (crate `wasapi`): loopback do sistema, dispositivo virtual, um aplicativo (loopback de processo); listas de dispositivos e de aplicativos, tom de teste, volume por aplicativo (Mixer de volume) |
| 2. Componentes | `pcm-link` | PCM entre dois processos: um buffer circular sem bloqueios em memória compartilhada e um evento de ativação |
| 2. Componentes | `voice-link` | O áudio do microfone do headset (modo de desenvolvedor): PCM mono reproduzido no dispositivo de saída escolhido (WASAPI), a captura convertida em mono (downmix) para o envio e os codecs de voz CVSD / mSBC / LC3-SWB em payloads SCO |
| 2. Componentes | `le-audio` | LE Audio: a lógica sem BTstack nem Windows (números atribuídos, LTV, PDUs de PACS / ASCS, predefinições, os modelos CSIP / VCP / MCP / CCP) |
| 3. Motor | `session-host` | Executa o trabalho vinculado à sessão (listas de dispositivos, captura, reprodução) por trás de uma única fachada, `SessionHost`, seja no processo do núcleo ou no agente de sessão (`--session-agent`) por meio de um pipe nomeado |
| 3. Motor | `bt-host` | Executa a BTstack em uma thread própria, controlada por comandos e eventos tipados: GAP, A2DP Source, AVRCP, SDP, canais RFCOMM para a passagem direta (`rfcomm.*`), chaves de conexão, os serviços SDP de um dispositivo, AFH, carregamento de firmware e carregadores de chip (`bringup`), a sondagem do chip e os scripts do chip, captura HCI (`.pklg`), LE Audio (`le/`) |
| 3. Motor | `pipeline` | Buffers circulares de PCM, conversão de formato, downmix, codificação, payloads de mídia, cadência de envio, ABR |
| 4. Núcleo | `bluecaster-core` (diretório `core`) | A máquina de estados, as reconexões, suspensão / retomada, os perfis, as configurações e a migração da v1, a sincronização de volume, o silenciamento da saída, a verificação de atualizações, o download do firmware Realtek, o cliente do teste com receptor, as estatísticas, os protocolos de fabricante (`vendor/`) |
| 4. Núcleo | `ipc` | Os tipos do protocolo compartilhados pelo núcleo e pela janela (serde; tipos TypeScript gerados com `ts-rs`) e o enquadramento do pipe |
| 4. Núcleo | `ui-model` | A lógica da janela sem a janela: o estado do núcleo como a janela o vê, as traduções, a formatação e as regras das telas; um simples `cargo test` cobre tudo isso |
| 4. Núcleo | `ui-host` | A parte do processo da janela fora da interface: a conexão com o núcleo, as atualizações dentro do aplicativo (assinaturas verificadas com `minisign-verify`), o complemento de serviço, o controle de instância única e o registro |
| 5. Programas | `bluecaster-core-exe` (`app/src/core`) | `bluecaster-core.exe`: núcleo, área de notificação (`tray-icon` em um loop de eventos `tao`), servidor IPC, `--cli` |
| 5. Programas | `bluecaster-ui` (`app/src/ui`) | `bluecaster.exe`: as telas, os controles e o tema, construídos sobre o GPUI (`gpui-kit`), e a janela do janela da área de notificação |
| 5. Programas | `bluecaster-driver` (`app/src/driver`) | `bluecaster-driver.exe`: o auxiliar elevado |

## Caminho do áudio e threads {#audio-path-and-threads}

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    out["Saída de áudio do sistema<br>(loopback / dispositivo virtual / um aplicativo)"]
    out --> cap["thread capture:<br>WASAPI, orientada a eventos<br>(geralmente float32, 44.1–96 kHz)"]
    cap -->|"buffer circular<br>sem bloqueios (PCM)"| enc["thread encode:<br>conversão, downmix, codificador,<br>payload de mídia + cabeçalho RTP, ABR"]
    enc -->|"buffer circular sem<br>bloqueios (pacotes)"| stack["thread bt-runloop: BTstack → AVDTP → L2CAP → HCI"]
    stack --> usb["hci-transport → WinUSB → adaptador Bluetooth USB → rádio"]
    usb -.-> hp["Fones de ouvido / alto-falantes"]
```

| Thread | Prioridade | Trabalho |
|:-------|:---------|:-----|
| capture | MMCSS "Audio" | Lê o WASAPI; preenche com silêncio os trechos sem som |
| encode | MMCSS "Pro Audio" | Converte o PCM para o formato de entrada do codificador, codifica blocos inteiros do codificador (o restante espera a próxima rodada) e empacota os quadros em payloads de mídia, em rodadas de cerca de 10 ms para que os pacotes saiam de forma regular |
| bt-runloop | -- | O loop de execução da BTstack; envia um pacote da fila sempre que o L2CAP pode enviar. Cada vez que um pacote entra na fila, a fila de envio (64 pacotes) descarta os pacotes que esperam há 100 ms (350 ms quando o adaptador não descarta pacotes), começando pelo mais antigo. Somente os pacotes do canal de mídia são descartáveis (flushable): o adaptador descarta um pacote que não conseguiu entregar em 100 ms |
| USB | -- | Transferências WinUSB: três leituras em andamento em cada pipe IN (eventos, dados ACL), uma fila de escrita para os comandos e outra para os dados ACL (até 8 transferências em andamento) |
| core | Normal | Máquina de estados, IPC (tokio; as filas da passagem direta RFCOMM, por conexão), configurações, estatísticas (4 Hz), verificação de atualizações |

- **Sem alocação nem bloqueios**: depois que uma transmissão começa, o caminho do áudio não aloca memória nem adquire nenhum bloqueio.
- **Estatísticas**: contadores atômicos que o núcleo lê quatro vezes por segundo.
- **Acesso à BTstack**: a BTstack não é thread-safe, por isso as outras threads enviam a ela comandos que são executados na thread bt-runloop.

## Núcleo e IPC {#core-and-ipc}

A janela se comunica com o núcleo pelo pipe nomeado do usuário `\\.\pipe\bluecaster-<user SID>`. A DACL do pipe permite acesso apenas a esse usuário. As mensagens são quadros JSON prefixados pelo comprimento.

### Sequência de conexão {#connection-sequence}

1. A janela envia `hello { protocol, client }`.
   - Um núcleo com outra versão de protocolo responde `reject`. A janela então informa que os dois programas são de versões diferentes.
   - Caso contrário, o núcleo responde `welcome { protocol, server, features }`. `features` indica as extensões do protocolo (`rfcomm`).
2. O núcleo envia um `snapshot`: todo o seu estado (adaptador, dispositivos, transmissão, perfis, configurações, atualização) e um número de revisão.
3. A partir daí, o núcleo envia `event`s com as alterações. Se a janela perder uma revisão, a janela solicita um novo instantâneo.
4. Cada ação é uma `request { id, method, params }`, respondida com uma `response { id, result | error }`. Os grupos de métodos são `state.*`, `stream.*`, `device.*`, `profile.*`, `settings.*`, `adapter.*`, `audio.*`, `diag.*`, `receiver.*`, `rfcomm.*` e `app.*`.

### Erros, assinaturas e outros clientes {#errors-subscriptions-and-other-clients}

- **Outros programas** usam o mesmo pipe; consulte [Integração (IPC)](integration).
- **Nome antigo do pipe**: as versões anteriores à 3.0.0 chamavam o pipe de `\\.\pipe\a2dpwb-<user SID>`. O núcleo também aceita conexões nesse nome por pelo menos 6 meses após a 3.0.0.
- **Os erros** são códigos com parâmetros (por exemplo, `adapter.driver_missing`), não textos. A janela os traduz e mostra a solução ao lado da mensagem.
- **Os dados de alta frequência** (qualidade da conexão, o registro) são enviados apenas enquanto uma tela está inscrita para recebê-los.

### Máquina de estados da conexão {#connection-state-machine}

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Connecting: Iniciar
    Connecting --> Streaming: transmissão iniciada
    Connecting --> Idle: parado
    Connecting --> Error: falha de inicialização /<br>conexão / codec
    Streaming --> Reconnecting: conexão perdida
    Reconnecting --> Streaming: reconectado
    Reconnecting --> Error: falha na reconexão
    Streaming --> Idle: Parar
    Error --> Connecting: Iniciar novamente
```

| Situação | Tentativas |
|:----------|:---------|
| Falha na conexão | Até 3 |
| Conexão perdida | Até 3 |
| Conexão perdida após reiniciar a pilha (depois da suspensão ou depois que um adaptador parou de funcionar) | Até 10 |

Quando o PC entra em suspensão, o núcleo para a BTstack sem contar a conexão perdida como falha. O núcleo reconecta quando o PC sai da suspensão.

## Atribuição do driver {#driver-assignment}

O Windows 8 e as versões posteriores incluem o driver WinUSB assinado pela Microsoft (`winusb.inf`). O `bluecaster-driver.exe` faz o mesmo que "Atualizar driver > Permitir que eu escolha > WinUsb Device" do Gerenciador de Dispositivos, por meio da SetupAPI:

1. Abre o adaptador pela ID da instância do dispositivo.
2. Grava um valor `DeviceInterfaceGUIDs` em `Device Parameters`, para que o WinUSB registre uma interface de dispositivo para o adaptador.
3. Seleciona o modelo "WinUsb Device" de `%SystemRoot%\INF\winusb.inf` e o instala com `DiInstallDevice`.
   - O driver incluído no Windows é assinado, por isso nenhum certificado é instalado.
   - Já o Zadig e a libwdi assinam um INF gerado com um certificado autoassinado.
4. **Restaurar**: remove o dispositivo (`DiUninstallDevice`) e o enumera novamente.
   - O Windows então escolhe de novo o driver mais bem classificado (normalmente o `BthUSB` ou o driver do fabricante).
   - O driver anterior do adaptador fica registrado na pasta de configurações (`driver\`) e é comparado com o resultado após a restauração.
   - `restore --records <folder>` restaura todos os adaptadores registrados em uma única execução elevada. O desinstalador usa esse comando depois de perguntar ao usuário.

**Elevação**:
- O núcleo nunca é executado como administrador.
- Para uma atribuição ou restauração, o núcleo inicia o auxiliar com uma solicitação do UAC (`ShellExecuteEx` "runas") e lê o resultado JSON do auxiliar.
- Listar os adaptadores e seus drivers não exige elevação.

```mermaid
sequenceDiagram
    participant Core as bluecaster-core
    participant Drv as bluecaster-driver (elevado)
    participant Win as Windows (SetupAPI)
    Core->>Drv: início com uma solicitação do UAC
    alt Atribuir
        Drv->>Win: DeviceInterfaceGUIDs<br>em Device Parameters
        Drv->>Win: instalar winusb.inf<br>(WinUsb Device)
    else Restaurar
        Drv->>Win: remover o dispositivo<br>e enumerá-lo novamente
        Win->>Win: escolhe de novo o<br>melhor driver
    end
    Drv-->>Core: resultado (JSON)
```

## Módulos principais {#key-modules}

### Escolha do codec (`codec::caps`) {#codec-choice-codeccaps}

O `codec::caps` lê o que o dispositivo remoto oferece e decide com qual codec, taxa de amostragem e qualidade transmitir.

- **Recursos do dispositivo remoto**: analisa os elementos padrão de SBC e AAC e os codecs de fabricante.
  - O aptX LL é reconhecido com os dois Vendor IDs.
  - O aptX Adaptive é reconhecido em receptores R1 e R2 e só pode ser usado com 48 kHz estéreo.
- **Escolha do codec**: o modo Automático escolhe o codec com a maior qualidade de som que o dispositivo remoto oferece.
  - Se o dispositivo remoto não oferecer um codec solicitado, o codec que o Automático escolheria o substitui. Os perfis sempre usam essa alternativa (desde o issue #86). A linha de comando só usa a alternativa com `--fallback`; caso contrário, informa um erro.
  - Um codec escolhido no próprio cartão, mesmo que o dispositivo remoto não o ofereça (o `codec_forced` do perfil), é solicitado assim mesmo, sem alternativa (`RemoteCaps::forcing`).
  - Um codec cujo cartão oferece mais do que o dispositivo remoto informa (`unlisted_options`) é configurado a partir de `RemoteCaps::unlisted`.
- **Configuração de seleção automática** (`auto_codec`, Codecs > Selecionar automaticamente o codec de maior qualidade): enquanto essa configuração está ativada, todos os perfis A2DP usam o modo Automático, com as configurações padrão desse modo.
  - Uma única configuração para todos os dispositivos desde o esquema 5.
  - O perfil do dispositivo mantém o codec escolhido para quando a configuração for desativada.
- **Ordem dos codecs**: segue a ordem que o usuário definiu arrastando os cartões do dispositivo (o `codec_order` do perfil; `codec::AutoOrder`, vazio significa maior qualidade de som primeiro).
  - A ordem vale para a escolha do Automático e para a alternativa de um codec escolhido, inclusive com a seleção automática.
  - FastStream, Opus 05 e SSC nunca são a escolha do Automático nem uma alternativa.
- **Taxa de amostragem da família aptX**: 44.1 ou 48 kHz, entre as taxas que o dispositivo remoto anuncia. O WASAPI reamostra a captura.
  - O aptX Adaptive usa 48 kHz, ou 96 kHz quando essa taxa é escolhida, a qualidade é Alta e o receptor é R2 e anuncia 96 kHz.
- **Taxa de amostragem em Automático** (também com a seleção automática): solicita 48 kHz. Se o receptor não anunciar 48 kHz, o seletor de cada codec escolhe a melhor taxa que o receptor anuncia (issue #86: não a taxa mais alta anunciada nem a taxa de mixagem do Windows).
- **Qualidade**: a qualidade do perfil é mapeada para os níveis que o codec oferece (`Quality::for_codec`, issue #86):

  | Codec | Qualidades |
  |:------|:----------|
  | LDAC | Alta / Média (`sq`) / Baixa (`mq`) |
  | LHDC V5 | Alta / Média-alta (`mhq`) / Média (`sq`) / Baixa (`mq`) |
  | aptX Adaptive | Alta / Baixa latência |
  | Todos os outros codecs | Alta (a maior taxa de bits que o dispositivo aceita) |

  Uma qualidade que o codec não tem mais (Standard / Mobile do aptX Adaptive, os níveis mais baixos do AAC) funciona como Alta.
- **Recursos registrados**: para cada codec que o dispositivo ofereceu, o `codec::caps` registra o que o dispositivo informa (`KnownCodecs.caps`: taxas de amostragem, profundidades de bits, taxa de bits máxima; `RemoteCaps::listed_*`). As configurações do codec então oferecem apenas esses valores. A faixa de bitpool do SBC já era registrada.

<details markdown="1">
<summary>Atualizar a partir das versões beta da 2.0.2</summary>

As versões beta da 2.0.2 tinham uma única ordem de codecs para todos os dispositivos, o `auto_order` do settings.json. Essa configuração agora é ignorada.

</details>

### Host Bluetooth (`bt-host`) {#bluetooth-host-bt-host}

**Responsabilidades**:

- **Pilha**
  - Executar a BTstack com o transporte HCI USB (ou TCP) em uma thread própria
  - Registrar os endpoints de transmissão: codecs de fabricante (LDAC, aptX HD, aptX, aptX LL, LHDC V5, FastStream, Opus, Opus 05, aptX Adaptive, SSC), além de SBC (usado também pelo SBC XQ) e AAC: 12 no total (`MAX_NR_AVDTP_STREAM_ENDPOINTS` da BTstack)
  - Criar os registros SDP: A2DP Source, AVRCP Controller, AVRCP Target e HFP Audio Gateway (somente para o nível de bateria, enquanto essa configuração estiver ativada)
- **Conexões**
  - Gerenciar o pareamento SSP (Just Works, General Bonding; chaves de conexão persistentes)
  - Encerrar uma conexão semiaberta após o tempo limite de conexão, para que as novas tentativas funcionem
  - Tentar novamente uma conexão que falhou (até 3 tentativas) e distinguir as causas: sem resposta, conexão sem dados, o dispositivo encerrou a conexão, autenticação
  - Descartar uma chave de conexão que o dispositivo não reconhece mais e parear novamente
  - GAP inquiry para a busca de dispositivos
- **Controle do áudio e qualidade da conexão**
  - Volume absoluto do AVRCP e os botões dos fones de ouvido
  - Classificação de canais AFH do host e leituras de RSSI / AFH para a exibição da qualidade da conexão
- **Carregamento de firmware**
  - Realtek e Broadcom por meio dos drivers de chipset da BTstack
  - Intel (bootloaders legados e TLV) em Rust, na interface comum de carregadores de chip (`bringup`)
  - A tela Adaptadores mostra o progresso do carregamento enquanto o adaptador é iniciado
- **Modo de desenvolvedor**
  - A sondagem do chip: o que um adaptador responde a comandos de leitura padrão, como relatório JSON em `logs\probe\`
  - Os scripts do chip: solicitações escritas como texto, executadas em um adaptador com WinUSB
  - Os serviços SDP que um dispositivo conectado informa
- **Captura HCI** (`.pklg`), incluindo o estabelecimento da conexão quando a captura começa com a conexão já em andamento

**Principais APIs da BTstack usadas**:
- `a2dp_source_create_stream_endpoint()` — Registrar os endpoints de codec
- `a2dp_source_establish_stream()` — Conectar ao receptor A2DP
- `a2dp_source_set_config_other()` — Configurar um codec específico do fabricante
- `a2dp_source_stream_send_media_payload_rtp()` — Enviar áudio codificado com cabeçalho RTP (LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus)
- `a2dp_source_stream_send_media_packet()` — Enviar pacotes de mídia brutos sem cabeçalho RTP (aptX, aptX LL, FastStream) ou com o cabeçalho RTP próprio do BlueCaster (aptX Adaptive)

### Captura de áudio (`audio-capture`) {#audio-capture-audio-capture}

Captura o áudio em tempo real por meio da Windows Audio Session API.

- **Fontes**: loopback do sistema do dispositivo de saída padrão, loopback de um dispositivo (virtual) escolhido ou loopback de processo de um aplicativo e dos processos filhos dele (Windows 10 build 19041 ou posterior)
- **Formato**: entrega o formato de mixagem do modo compartilhado do dispositivo (geralmente float32). O pipeline o converte para o codificador.
- **Modo Aplicativo**: aguarda o aplicativo iniciar e volta a capturá-lo depois de uma reinicialização
- **Volume do aplicativo** (`mixer`): define o volume e o silenciamento de um aplicativo na saída padrão, como faz o Mixer de volume do Windows.
  - O volume de uma sessão se aplica à captura por loopback.
  - Isso continua valendo mesmo enquanto o núcleo silencia essa saída durante uma transmissão com loopback do sistema (`bluecaster-core::mute_output`).

### Protocolos de fabricante (`bluecaster-core::vendor`) {#vendor-protocols-bluecaster-corevendor}

Alguns fones de ouvido só oferecem um codec ou uma taxa de bits depois que o aplicativo do fabricante ativa um modo pelo serviço RFCOMM próprio dos fones. Um módulo por fabricante faz o mesmo pela conexão do BlueCaster e reconhece os fones pela ID do fabricante no registro Device ID. Para fones sem esse registro, o módulo procura um serviço que só os fones desse fabricante oferecem. O módulo nunca se baseia no nome do dispositivo, porque o usuário pode alterá-lo.

| Fabricante | Quando é executado | O que o módulo faz |
|:-------|:----------|:---------------------|
| **Huawei / Honor** | Um perfil solicita LDAC e os fones não o informam. Nunca no Automático | Ativa o modo "qualidade de som em primeiro lugar" dos fones e conecta novamente. Se o LDAC ainda não aparecer, o módulo desativa o modo outra vez nos fones em que o modo estava desativado |
| **OPPO** | Há uma transmissão com LHDC V5 (escolhido ou pelo Automático) | Solicita Hi-Res aos fones uma vez e reconecta uma vez para ler o que eles passam a informar. O resultado é registrado com os codecs do dispositivo (`device_codecs.json`) até que `device.forget_codecs` o apague |

Desenvolvedor > Transmissão > Fabricantes define quando cada módulo é executado (Automático, Sempre, Nunca) e oferece as opções próprias do fabricante.

### Pareamentos (`link_keys`, `win-sys::bt_keys`) {#pairings-link_keys-win-sysbt_keys}

- **As chaves de conexão** são armazenadas em `link_keys.txt`.
- **Importação do Windows**: ao adicionar dispositivos, o núcleo pode importar as chaves que a pilha Bluetooth do Windows armazenou para o adaptador que o BlueCaster usa agora.
  - `bluecaster-driver.exe windows-keys` lê essas chaves (uma solicitação do UAC).
  - As chaves que o BlueCaster já tem são mantidas.
  - Os dispositivos de áudio importados são salvos com os nomes que têm no Windows.
- **O modo de desenvolvedor** mostra a chave de conexão de um dispositivo e os serviços SDP que o dispositivo informa.

#### Criptografia dos arquivos de chaves {#key-file-encryption}

- Os arquivos de chaves em `pairing\` (chaves de conexão, vínculos LE, conjuntos coordenados, chaves LE obtidas do Windows, chaves do Windows substituídas) são criptografados com DPAPI para o usuário do Windows (`win-sys::dpapi`).
- Outros usuários não conseguem lê-los, nem outro PC para o qual os arquivos sejam copiados.
- Os arquivos em texto simples de versões anteriores são lidos e regravados criptografados.
- Um arquivo que não pode ser descriptografado é mantido como `<nome>.undecryptable`, e os dispositivos dele são pareados novamente.
- O próprio BlueCaster guarda o TLV LE da BTstack (o `TlvStore` de `btstack-sys`, com o conteúdo que o `btstack_tlv_windows` gravava).
- O `keys_for_windows.json`, que o auxiliar elevado lê durante uma restauração, continua em texto simples, porque o auxiliar pode ser executado como outro administrador. O arquivo é excluído quando o auxiliar é encerrado.

### Codificadores de áudio {#audio-encoders}

| Codificador | Biblioteca | Taxa de bits | Recursos |
|---------|---------|---------|----------|
| LHDC V5 | lhdcv5-enc (port em C do codificador do AOSP) | 400/500/900/1000 kbps (Baixa/Média/Média-alta/Alta), limitado ao máximo informado pelo receptor, ABR 160–400 kbps | 16/24 bits, quadros de 5 ms, cabeçalho de payload de mídia de 2 bytes, cabeçalho RTP; baixa latência quando o receptor a informa (codifica a cada 10 ms em vez de 20; com ABR desativada, adiciona a proteção da fila descrita abaixo) |
| LDAC | libldac (AOSP) | 330/660/990 kbps | Modos Alta/Média/Baixa (HQ/SQ/MQ), ABR |
| aptX Adaptive | aptx-adaptive (codificador em Rust puro de AKS-Logic/aptx-adaptive-linux, MIT) | 427 kbps em Alta, 265 kbps em Baixa latência (receptores R2: 270); a ABR reduz para 364/318 (R2: 270/204) | 48 kHz estéreo (96 kHz em Alta quando escolhido, para um receptor R2 que informa essa taxa: 646/340/255 kbps), 24 bits; um pacote do codec por pacote de mídia, após o cabeçalho RTP próprio do BlueCaster; ABR em Alta; o Automático o escolhe depois de LHDC V5 e LDAC |
| Opus | libopus 1.6.1 | 256 kbps (estéreo; mono, a metade) | Opus A2DP do Android: 48 kHz, quadros de 20 ms (10 ms se o receptor só tiver essa opção), VBR restrita limitada ao payload de mídia, um quadro por pacote, cabeçalho de payload de mídia de 1 byte, cabeçalho RTP |
| SSC | ssc-enc (codificador SSC de código aberto, baseado no CELT do libopus 1.1) | 192 kbps (96 kHz: 584); a ABR reduz para 128/88 (96 kHz: 291/152); no máximo 128 para um receptor sem o sinalizador de taxa ilimitada | Samsung Scalable / Seamless Codec: 44.1/48 kHz com 16 bits, 48 kHz com 24 bits, 96 kHz com 24 bits, estéreo; quadros de 864 amostras com um cabeçalho de 4 bytes que indica a taxa de bits; um quadro por pacote (dois a 291 e 152 kbps), sem cabeçalho de payload de mídia, cabeçalho RTP cujo carimbo de data/hora conta pacotes |
| aptX HD | libopenaptx | 576 kbps | Entrada de 24 bits, taxa fixa, cabeçalho RTP |
| aptX | libopenaptx | 352/384 kbps (44.1/48 kHz) | Estéreo de 16 bits, sem cabeçalho RTP |
| aptX LL | libopenaptx | 352 kbps | Latência de ~32 ms, sem cabeçalho RTP, pacotes ≤ ~7.5 ms |
| AAC | fdk-aac | até 256 kbps (no máximo a taxa de bits informada pelo receptor) | AAC-LC, transporte LATM |
| SBC XQ | o mesmo codificador SBC | ~385/505/552 kbps | Canal duplo, bitpool 47 / 43 a 44.1 / 48 kHz (Alta); somente quando o SBC do receptor permite canal duplo e um bitpool de pelo menos 29 (o bitpool fica então limitado ao máximo do receptor, como no PipeWire); compartilha com o SBC o endpoint de transmissão, o cabeçalho de payload de mídia e o cabeçalho RTP |
| SBC | Port em Rust do codificador do Bluedroid | até ~345 kbps | Base obrigatória do A2DP; idêntico bit a bit ao codificador em C (testado em todas as configurações) |
| FastStream | o mesmo codificador SBC | 198/216 kbps (44.1/48 kHz) | Codec de fabricante da CSR, somente na direção de música (sem canal de retorno de voz): SBC joint stereo com bitpool 29, quadros preenchidos até 72 bytes, 3 por pacote, sem cabeçalho de payload de mídia e sem cabeçalho RTP (como no PipeWire); nunca é escolhido pelo Automático |

#### Proteção da fila do LHDC V5 {#lhdc-v5-queue-guard}

Vale quando a baixa latência está ativada e a ABR está desativada.

- **Redução**: enquanto a fila de envio tiver média de 12 pacotes ou mais durante um segundo, o codificador desce um nível (1000, 900 e depois 500 kbps), com pelo menos 2 s entre as mudanças.
- **Aumento**: após um minuto sem problemas, o codificador sobe um nível novamente.
- **Espera crescente**: se um aumento não se mantiver por 30 s, a espera dobra, até 10 minutos.

#### ABR do LHDC V5 {#lhdc-v5-abr}

- **Níveis**: os níveis do Android, de 160 a 400 kbps (de 256 a 400 em 96 e 192 kHz).
- **Redução**: igual à do Android. A cada 4 pacotes enviados, se a média da fila de envio for maior que 0, a taxa de bits cai para o nível mais baixo.
- **Início da transmissão**: nos 3 primeiros segundos de uma transmissão, a taxa de bits só cai quando a fila tem média de 4 pacotes ou mais.
- **Aumento**: próprio do BlueCaster. O Android espera 3000 pacotes por nível (cerca de um minuto). O BlueCaster sobe um nível a cada 5 s de fila vazia.
- **Nova tentativa**: um nível em que a fila ficou congestionada é testado novamente após a mesma espera do SBC: 10 s, que dobram a cada novo congestionamento nesse nível, até 2 minutos.

#### ABR estendida {#extended-abr}

Modo de desenvolvedor, `abr_extended`.

- **LHDC V5**:
  - Recebe mais níveis acima de 400 kbps, nas taxas do codificador (480 / 500, 900, 1000 kbps), limitados pelo máximo do receptor e pela MTU.
  - A ABR continua começando em 400 kbps.
  - Acima de 400 kbps, uma fila com média de 12 pacotes ou mais durante um segundo faz descer um nível, e a próxima redução espera 1 s.
  - Acima de 400 kbps, um aumento tolera até 3 pacotes na fila.
  - Picos mais curtos são normais nessas taxas e não contam como congestionamento.
  - A 400 kbps ou menos, a redução do Android para o nível mais baixo continua valendo.
- **LDAC**: mantém a ABR do libldac e adiciona um aumento próprio.
  - Sobe um degrau na escala (MQ, 396, 492 kbps, SQ, HQ) a cada segundo em que a fila permanece vazia.
  - Memoriza os congestionamentos da mesma forma que o SBC.

#### Interface dos codificadores {#encoder-interface}

- Todos os codificadores implementam o trait `codec::Encoder`. Um codificador informa o formato PCM e o número de quadros que uma chamada consome, e retorna quadros do codec.
- O libopenaptx espera grupos de 4 amostras estéreo como PCM de 24 bits compactado em little-endian.
  - Os wrappers do aptX convertem as amostras de 16 ou 32 bits para esse formato.
  - A entrada mono é duplicada nos dois canais.

## Elementos de informação de codecs de fabricante {#vendor-codec-information-elements}

Os codecs não padrão são registrados como Vendor Specific no AVDTP:

| Codec | Vendor ID | Codec ID |
|-------|-----------|----------|
| LHDC V5 | Savitech (0x0000053A) | 0x4C35 |
| LDAC | Sony (0x0000012D) | 0x00AA |
| aptX Adaptive | Qualcomm (0x000000D7) | 0x00AD |
| Opus | Google (0x000000E0) | 0x0001 |
| aptX HD | Qualcomm (0x000000D7) | 0x0024 |
| aptX | APT (0x0000004F) | 0x0001 |
| aptX Low Latency | CSR (0x0000000A) ou Qualcomm (0x000000D7) | 0x0002 |
| FastStream | CSR (0x0000000A) | 0x0001 |
| Opus 05 | The Linux Foundation (0x000005F1, PipeWire) | 0x1005 |
| SSC | Samsung (0x00000075) | 0x0103 |

AAC e SBC usam os Codec IDs padrão do A2DP definidos na especificação do A2DP.

### Tamanhos e estrutura dos elementos {#element-sizes-and-layout}

Tamanhos dos elementos de informação de codec (incluindo os 6 bytes de Vendor ID/Codec ID):

- **aptX**: 7 bytes (byte 6 = taxa de amostragem / modo de canal)
- **aptX HD**: 11 bytes (byte 6 como no aptX, mais 4 bytes reservados); estéreo é obrigatório
- **aptX LL**: 8 bytes, ou 17 bytes quando o receptor ativa o sinalizador estendido ("new caps").
  - O BlueCaster registra um único endpoint aptX LL e configura a transmissão com o Vendor ID que o receptor usou.
- **LHDC V5**: 11 bytes (`a2dp_vendor_lhdcv5_constants.h` do Android). Somente estéreo.
  - Byte 6: taxas de amostragem (0x20 44.1k, 0x10 48k, 0x04 96k, 0x01 192k)
  - Byte 7: profundidade de bits (0x04 16 bits, 0x02 24 bits) e os limites mínimo/máximo de taxa de bits do receptor
  - Byte 8: subversão do codec (0x01 = V5 ver.1) e 0x10 = quadros de 5 ms
  - Bytes 9-10: recursos opcionais (baixa latência, sem perdas, JAS, AR, META)
  - O BlueCaster solicita baixa latência (byte 9, 0x40) quando a baixa latência está ativada nas configurações do LHDC V5 e o receptor a informa. O BlueCaster não oferece nenhum dos outros recursos.
  - Os limites de taxa de bits do receptor são devolvidos na configuração e aplicados ao codificador, como faz o Android.
  - Os pacotes de mídia levam um cabeçalho de payload de 2 bytes: número de quadros << 2 (bits de latência 0) e um número de sequência.
- **FastStream**: 8 bytes (`a2dp_faststream_t` do PipeWire).
  - Byte 6: direção (0x01 sink = música, 0x02 source = voz)
  - Byte 7: no nibble baixo, as taxas do receptor (0x2 44.1k, 0x1 48k); no nibble alto, a taxa da fonte (0x2 16k)
  - O BlueCaster oferece e configura somente a direção de música.
- **Opus**: 7 bytes (`a2dp_vendor_opus_constants.h` do Android).
  - Byte 6: bits 2..0 modo de canal (0x01 mono, 0x02 estéreo, 0x04 mono duplo), bits 4..3 duração do quadro (0x08 10 ms, 0x10 20 ms), bit 7 48 kHz
  - O BlueCaster oferece mono e estéreo, 10 e 20 ms, e configura estéreo com 20 ms (mono somente para entrada mono e um receptor que ofereça mono).
  - Os pacotes de mídia levam um pacote Opus após um cabeçalho de payload de 1 byte (número de quadros 1 nos 4 bits baixos).
- **aptX Adaptive**: 40 bytes.
  - O evento de recursos da BTstack corta as informações de codec do receptor para 30 bytes, que ainda contêm tudo o que o BlueCaster usa.
  - SET_CONFIGURATION: 48 kHz com tipo de fonte 2 (codificador no host: o próprio receptor controla o tempo da reprodução), estéreo.
  - Um receptor R1 recebe de volta os próprios bytes de latência alvo, com LL0 elevada para pelo menos 80 ms e uma latência HQ zero substituída por 200 ms.
  - Um receptor R2 recebe o bloco R2 próprio da fonte.

### Cabeçalho RTP {#rtp-header}

**Com ou sem RTP**:

| Cabeçalho RTP | Codecs |
|:-----------|:-------|
| Cabeçalho RTP de 12 bytes | LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus |
| **Sem** cabeçalho RTP (como fazem o Android e o PipeWire), para que toda a MTU do L2CAP fique disponível para os quadros aptX | aptX, aptX LL, FastStream |
| Cabeçalho RTP de 12 bytes próprio do BlueCaster (a BTstack não adiciona nenhum) | aptX Adaptive |

O **aptX Adaptive** envia um pacote do codec por pacote de mídia, após o cabeçalho RTP próprio do BlueCaster:

- Tipo de payload 96
- Número de sequência +1 por pacote
- Carimbo de data/hora = as amostras por canal no pacote (não um relógio)
- SSRC = o modo de latência do receptor (0x000000A3 HQ, 0x000000A1 LL)
- O payload tem os bytes trocados em palavras de 16 bits.
- Os pacotes HQ têm 656 bytes (12 ms), e os LL, 348 bytes (10 ms).
- O Automático classifica o aptX Adaptive acima do aptX clássico, do Opus e do AAC e abaixo do LHDC V5 e do LDAC (a ordem do issue #86).

## Configurações e arquivos {#settings-and-files}

Tudo é armazenado na pasta de configurações, `%APPDATA%\BlueCaster`, ou na pasta indicada pela variável de ambiente `BLUECASTER_CONFIG_DIR`.

| Caminho | Conteúdo |
|:-----|:---------|
| `settings.json` | Configurações do aplicativo, com um `schema_version`; chaves desconhecidas são mantidas |
| `ui-state.json` | Estado da janela mantido entre as inicializações: a atualização adiada com **Mais tarde**, a opção **Mostrar apenas codecs compatíveis** e um aviso dispensado |
| `profiles.json` | Perfis |
| `devices\devices.txt` | Dispositivos conhecidos |
| `devices\le_audio_devices.txt` | LE Audio: as entradas LE Audio da lista de dispositivos |
| `devices\le_audio_sets.txt` | LE Audio: os conjuntos coordenados dos dispositivos salvos (somente os endereços dos membros; os dois fones de um par são um único dispositivo) |
| `devices\device_codecs.json` | O que cada dispositivo clássico ofereceu na última conexão (e se foi solicitado Hi-Res a fones OPPO) |
| `pairing\link_keys.txt` | Chaves de conexão: fones pareados com a v1 ou a 2.0.x reconectam sem parear novamente |
| `pairing\le_audio_bonds.tlv`, `pairing\le_audio_csip.txt` | LE Audio: vínculos LE (com os valores CCC persistentes do servidor GATT) e conjuntos coordenados |
| `pairing\windows_le_keys.txt`, `pairing\replaced_windows_keys.json` | Chaves LE obtidas do Windows até que uma pilha as adicione; as chaves do Windows que **Restaurar driver original** substituiu |
| `adapters\adapter_caps.json` | O que a pilha descobriu sobre cada adaptador (suporte a LE Audio, endereço, versão HCI, o nome que o Windows dá a ele) |
| `adapters\driver\<instance id>.json` | O driver anterior de cada adaptador ao qual o WinUSB foi atribuído |
| `firmware\` | Arquivos de firmware (`*.bin`, `*.hcd`, `ibt-*`; os da Intel também em `firmware\intel\`, como o linux-firmware os organiza); os arquivos que versões anteriores deixavam soltos na pasta de configurações são movidos para cá |
| `logs\<YYYY-MM-DD>\core.log`, `ui.log`, `driver.log` | Os registros do núcleo, da janela e do auxiliar de driver, uma pasta por dia (UTC); sem mascaramento |
| `hci_<date>_<time>.pklg` | Capturas HCI que você mesmo inicia (Diagnóstico). Elas contêm as chaves de pareamento, por isso não entram nos pacotes de diagnóstico |
| `logs\hci\*.pklg` | Capturas HCI: as do gravador de bordo, gravadas quando uma transmissão falha ou uma conexão é perdida (as 10 mais recentes) |
| `logs\probe\` | Relatórios da sondagem do chip e dos scripts do chip (os 10 mais recentes) |
| `logs\crash\` | Relatórios de falhas: um minidump (`*.dmp`) e um arquivo de texto por falha (os 5 mais recentes por programa) |
| `logs\bundles\*.zip` | Pacotes de diagnóstico (os 3 mais recentes) |
| `backup\v1\` | Uma cópia das configurações da v1, criada uma única vez na primeira inicialização da v2 |
| `backup\v2\` | Uma cópia das configurações e dos pareamentos da 2.0.x, criada uma única vez na primeira inicialização da 3.0.0 |
| `backup\profiles-before-codecs.json` | O `profiles.json` como estava antes de a tela Codecs juntar vários perfis de um dispositivo em um só (gravado uma vez) |

### Outras pastas {#other-folders}

- **Pasta do programa**: `%LOCALAPPDATA%\BlueCaster\`. Contém os três programas, o desinstalador e `licenses\` (`licenses\README.txt`, `licenses\bluecaster\LICENSE...`, `licenses\third-party\...`).
- **Cache de download do firmware**: `%TEMP%\bluecaster-cache`.

### Atualizar a partir de versões anteriores {#upgrading-from-earlier-versions}

- Os arquivos da v1 e da 2.0.x mantêm seus formatos.
- A 2.0.x usava `%APPDATA%\A2DPWB`. Na primeira inicialização, a 3.0.0 renomeia essa pasta e organiza os arquivos nas pastas acima.

## Sistema de build {#build-system}

- O **Cargo** compila os programas; eles não precisam do CMake.
  - Cada crate `-sys` compila sua biblioteca em C a partir do submódulo git em `extern/` com o MSVC, no `build.rs`.
  - Somente a ferramenta de desenvolvedor `tools/a2dp_decode` é compilada com o CMake.
- **A janela** é escrita em Rust, como o resto, então o Cargo sozinho compila o `bluecaster.exe`.
- **Tipos TypeScript** para ferramentas de terceiros: `cargo test -p ipc export_bindings` gera em `app/src/crates/ipc/bindings` os tipos TypeScript do protocolo IPC a partir dos tipos Rust.
- **Arquivos de idioma** (`app/lang/*.json`): são usados tanto pela janela quanto pelo menu da área de notificação do núcleo.
- **Versão de lançamento**: `installer/build-release.ps1` gera o instalador (Inno Setup, `installer/BlueCaster.iss`), o zip portátil e o manifesto do atualizador. Consulte [Compilação](building).

## Considerações importantes {#important-considerations}

- **Compatibilidade de adaptadores**: Realtek (os mais testados), CSR, Intel, Broadcom, MediaTek e outros ([Hardware verificado](hardware)).
  - Os adaptadores Realtek, e os Intel no modo bootloader, precisam receber o firmware na inicialização.
  - O firmware de alguns adaptadores limita a taxa de bits que se pode alcançar.
  - Adaptadores USB Bluetooth 5.0+ geralmente funcionam bem com LDAC.
- **Pareamento**: o BlueCaster usa SSP Just Works com General Bonding. As chaves de conexão são salvas em um arquivo local ou importadas do Bluetooth do Windows para o adaptador.
- **Segundo adaptador recomendado**: mantenha o Bluetooth integrado para o Windows e use um adaptador USB dedicado para o BlueCaster.
- **Prioridade da seleção automática de codec** (por qualidade de som, issue #86): LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC.
  - FastStream, Opus 05 e SSC são usados somente quando escolhidos.
  - Um codec escolhido que o dispositivo não oferece mais é substituído pelo primeiro codec disponível na ordem definida para o dispositivo.
  - Um codec escolhido no próprio cartão, mesmo que o dispositivo não o ofereça, é solicitado assim mesmo (`codec_forced`, sem alternativa).
