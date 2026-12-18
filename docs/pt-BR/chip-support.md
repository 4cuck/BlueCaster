---
title: Adicionar suporte a chips
layout: default
parent: Início
nav_order: 3.5
---

# Adicionar suporte a chips

O BlueCaster controla o adaptador Bluetooth diretamente (WinUSB). Por isso, o BlueCaster precisa fazer o mesmo que o driver do fabricante para Windows faz para o adaptador funcionar. Em muitos chips, isso significa carregar o firmware a cada inicialização.

| Fabricante | Compatíveis | Ainda não testados no hardware | Ainda sem carregador |
|:--|:--|:--|:--|
| Intel, Broadcom, CSR | Todos | | |
| Realtek | Todos os outros | | RTL8922D |
| MediaTek | MT7925, MT7921 | MT7927, MT7922, MT7902, MT7663 | Os demais chips da MediaTek (os mais antigos) |
| Qualcomm | | QCA61x4, QCA9377, WCN6855, WCN785x, AR30xx | QCA6290 |

Os chips "não testados" têm um carregador, mas o carregador ainda não foi testado em um adaptador real.

Os chips sem carregador ainda não funcionam, porque ninguém escreveu um carregador para eles. Para outro chip da MediaTek, comece pelo carregador dos MT79xx em `app/src/crates/bt-host/src/mediatek.rs`.

Esta página explica como adicionar um carregador.

- Você precisa de um adaptador com esse chip. Os mantenedores não têm um.
- Mesmo sem escrever código, você pode ajudar: as etapas 1 e 2 geram o relatório de que um colaborador precisa.

{: .note }
A [nota para desenvolvedores](../chip-bringup-dev) explica o design por trás dos carregadores e o que ainda está em aberto.

## Sumário
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## O que você precisa {#what-you-need}

- O adaptador, conectado a um PC com Windows 10 / 11
- BlueCaster 2.0.2 ou posterior (as etapas abaixo só precisam do aplicativo)
- Para escrever o carregador: um ambiente de compilação como em [Compilação](building), e o [USBPcap](https://desowin.org/usbpcap/) com o [Wireshark](https://www.wireshark.org/) para capturar o que o driver do Windows faz

## Etapa 1: Entregar o adaptador ao BlueCaster {#step-1-give-the-adapter-to-bluecaster}

1. **Configurações > Avançado > Modo de desenvolvedor**: ativado
2. **Adaptadores**: no cartão do adaptador, clique em **Substituir pelo driver WinUSB** (o Windows pede permissão de administrador). Para um chip que o BlueCaster ainda não consegue usar, esse botão só fica disponível no modo de desenvolvedor.
3. Se o cartão mostrar **Reconecte ou reinicie o Windows**, faça isso.

{: .warning }
Enquanto o adaptador usa o WinUSB, o Bluetooth do próprio Windows não consegue usar o adaptador. Em um notebook em que esse chip é o único Bluetooth, teclados, mouses e headsets conectados pelo Windows param de funcionar. Para recuperá-los, clique em **Restaurar driver original** no mesmo cartão.

## Etapa 2: Ler o que o chip informa (sondagem do chip) {#step-2-read-what-the-chip-says-chip-probe}

A sondagem do chip salva um relatório com o que o chip informa sobre si mesmo.

1. Na seção **Firmware** do cartão do adaptador, clique em **Ler informações do chip**.
2. A pilha Bluetooth para por um momento enquanto a sondagem é executada.
3. O Explorador de Arquivos abre o relatório: `probe-<date>_<time>.json` em `logs\probe\` na pasta de configurações (`%APPDATA%\BlueCaster`). O BlueCaster mantém os 10 relatórios mais recentes.

### O que a sondagem lê {#what-the-probe-reads}

A sondagem apenas lê: não envia HCI Reset nem comandos do fabricante.

| Solicitação | O que mostra |
|:--|:--|
| Read Local Version Information | Versão HCI / LMP, o fabricante (ID da empresa), a subversão LMP: muitas vezes a versão da ROM ou do firmware |
| Read BD_ADDR | O endereço do adaptador (zero ou um valor provisório em alguns chips antes de o firmware deles ser executado) |
| Read Local Supported Commands / Features, Read Buffer Size | O que o código em execução oferece: uma ROM costuma oferecer muito menos que o firmware |
| Read Local Name | Algumas ROMs informam o próprio nome |
| LE Read Local Supported Features, LE Read Buffer Size | O mesmo para LE |
| Descritor de dispositivo USB, strings de fabricante e de produto | Solicitações USB padrão pelo pipe padrão |

O relatório também registra:

- a configuração USB que o Windows informa (interfaces, endpoints)
- qualquer evento que o chip tenha enviado sem ser solicitado
- cada solicitação sem resposta. Um chip que não responde a nada até o firmware ser carregado já é uma descoberta por si só.

### Pela linha de comando {#from-the-command-line}

Use o VID:PID ou o ID da instância do adaptador (o cartão do adaptador mostra esses dados):

```bat
"%LOCALAPPDATA%\BlueCaster\bluecaster-core.exe" --cli -u 0e8d:7961 --probe
```

Antes, feche o BlueCaster pela área de notificação. Só um programa por vez pode usar o adaptador.

### Enviar um relatório {#sending-a-report}

Depois de **Ler informações do chip**, o cartão do adaptador mostra o que foi lido e um botão **Relatar no GitHub**.

1. Clique em **Relatar no GitHub**. O GitHub abre uma nova issue com estes dados já preenchidos: a versão, o adaptador, o resumo, a sua compilação do Windows e o próprio relatório.
2. Informe a origem do adaptador. Se for o adaptador integrado de um notebook, informe o modelo do notebook.

Se o relatório for longo demais para a issue, o campo **Probe report** fica vazio e o Explorador de Arquivos mostra o arquivo. Arraste o arquivo para esse campo; o GitHub não cria a issue sem ele.

- Os relatórios ficam em `%APPDATA%\BlueCaster\logs\probe`. O mais recente tem a data mais nova no nome.
- O relatório contém o endereço Bluetooth e o nome do adaptador, mas nada sobre os seus fones de ouvido.
- Um **Pacote de diagnóstico** (tela **Diagnóstico**) com as capturas HCI incluídas também contém os relatórios de sondagem, em `probe/`.

## Etapa 3: Capturar o que o driver do Windows faz {#step-3-record-what-windows-driver-does}

Uma sondagem mostra o estado do chip, não como alterá-lo. O driver do fabricante para Windows sabe como fazer isso. Capture o driver uma vez, e o carregador poderá repetir as mesmas etapas.

1. Clique em **Restaurar driver original** no cartão do adaptador, para que o driver do Windows volte a assumir o adaptador.
2. Instale o USBPcap e o Wireshark. Inicie o Wireshark como administrador e capture a interface USBPcap em que o adaptador está.
   - O `USBPcapCMD.exe` (na pasta do USBPcap) lista os dispositivos de cada hub raiz.
   - O adaptador integrado de um notebook fica em um hub interno, muitas vezes listado apenas como "Dispositivo Composto USB" ou pelo VID:PID.
   - Na dúvida, capture todas as interfaces USBPcap ao mesmo tempo.
3. Faça o driver carregar o firmware: desconecte e reconecte o adaptador. Para um adaptador integrado, clique em **Desabilitar dispositivo** e depois em **Habilitar dispositivo** no Gerenciador de Dispositivos. Um firmware que sobrevive a uma reinicialização a quente pode ser carregado só depois de um desligamento completo.
4. Pare a captura assim que o adaptador aparecer nas configurações de Bluetooth do Windows.
5. Encontre o descritor de dispositivo do adaptador (o VID:PID dele) entre os primeiros pacotes. Filtre pelo endereço do adaptador (`usb.bus_id == <bus> && usb.device_address == <address>`) e salve a captura.

### O que procurar {#what-to-look-for}

Nesta ordem:

- **Transferências de controle** antes de qualquer comando HCI: `bmRequestType` 0x40 / 0xC0 (do fabricante, OUT / IN) com seus `bRequest`, `wValue`, `wIndex`. Essas transferências costumam ler um ID de chip ou reiniciar uma parte do chip.
- **Comandos HCI** (solicitações de classe, `bmRequestType` 0x20) com opcodes de 0xFC00 a 0xFFFF: comandos do fabricante.
  - Uma longa sequência do mesmo opcode com parâmetros grandes é o envio do firmware.
  - As respostas mostram como cada parte é confirmada.
- **Eventos** que não são Command Complete / Status: eventos do fabricante (código 0xFF, ou um código próprio do fabricante, como 0xE4). Exemplos: "firmware iniciado", ou a confirmação de cada parte do firmware no lugar de um Command Complete.
- Dados **Bulk OUT** antes do primeiro HCI Reset: alguns chips recebem o firmware pelo pipe ACL.
- **De onde vem o arquivo**: compare os dados enviados com estes arquivos:
  - os arquivos na pasta do driver (Gerenciador de Dispositivos > detalhes do driver, ou `C:\Windows\System32\DriverStore\FileRepository\`)
  - os arquivos do chip no [linux-firmware](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/) (`mediatek/`, `qca/`). Esses arquivos podem ser redistribuídos, e os usuários do BlueCaster podem baixá-los.

Anote qualquer espera do driver entre as etapas (veja os carimbos de data/hora da captura). Um chip que ainda está reiniciando não responde.

{: .warning }
Trabalhe a partir de capturas, relatórios de sondagem e documentação do fabricante. Não copie nem siga de perto código GPL, como os drivers `btmtk` ou `btqca` do kernel Linux: o BlueCaster é licenciado sob Apache-2.0 ou MIT, e um carregador derivado deles não poderia ser incluído.

## Testar sem compilar: scripts de chip {#chip-scripts}

Antes de escrever um carregador, teste a sequência capturada no adaptador com um **script de chip**. Um script de chip descreve a sequência em texto, uma solicitação por linha. O script é executado no lugar da pilha Bluetooth.

- Alguém sem o adaptador pode escrever um script e enviá-lo para quem tem um.
- O resultado volta como um relatório, sem uma nova compilação.

### Executar um script {#running-a-script}

1. No modo de desenvolvedor, abra **Ferramentas > Escolher ferramentas** e ative **Ferramentas do chip e adaptadores incompatíveis**. Em seguida, abra **Ferramentas > Chip**.
2. Escolha o adaptador (no WinUSB).
3. Digite o script ou abra um arquivo.
4. Clique em **Executar**. A resposta de cada linha aparece abaixo.
5. **Exibir relatório** abre `script-<date>_<time>.json` em `logs\probe\`. O relatório inclui o script.

Pela linha de comando: `bluecaster-core --cli -u <adapter> --script <file>`.

### Linhas do script {#script-lines}

```text
# uma solicitação por linha; os números são hexadecimais (0x opcional), exceto wait, timeout= e chunk=
hci 1001                           # um comando HCI: opcode e depois os bytes de parâmetros
hci fc05 ff
bulk fc09 00 01 02                 # o mesmo pelo pipe bulk OUT
usb in vendor device 63 0 0 4      # control IN: tipo, destinatário, solicitação, valor, índice, comprimento
usb out vendor device 64 0 0 01    # control OUT: ..., e depois os bytes de dados
wait 100                           # milissegundos
expect e4 02 01 timeout=5000       # um evento: o código e os primeiros bytes de parâmetros
bootloader off                     # modo bootloader (ativado desde o início)
upload mediatek/patch.bin fc6f 01 01 chunk=240 ack=event:e4:02,01
upload-bulk patch.bin fc09 01      # o mesmo pelo pipe bulk OUT
```

- `hci` e `bulk` aguardam até 2 s pelo Command Complete ou Command Status do comando e registram a resposta, qualquer que seja o status.
- `upload` envia um arquivo da pasta de firmware em comandos desse opcode.
  - Cada comando leva os bytes de cabeçalho e até `chunk` bytes do arquivo (240 por padrão).
  - `upload` aguarda cada confirmação: `ack=complete` (padrão: um Command Complete ou Command Status do opcode com status 0) ou `ack=event:<code>[:<bytes>]`.
  - Um status de erro interrompe o envio.
- O script para na primeira linha que falhar (sem resposta, um erro, um arquivo ausente) e informa qual linha falhou.
- Os eventos que não respondem a nenhuma linha também ficam no relatório.

### Segurança {#safety}

- **Executadas sem perguntar**: apenas as solicitações conhecidas como somente leitura. São as leituras HCI padrão (parâmetros informativos e de status, Read Local Name, as leituras LE), as solicitações USB padrão de descritores, `wait`, `expect` e `bootloader`.
- **Executadas só com a sua permissão**: um script com qualquer outra linha. Clique em **Executá-las** abaixo da lista dessas linhas, ou use `--allow-writes` na linha de comando.
- **Nunca executadas**: comandos do fabricante que podem gravar em uma memória que o chip mantém mesmo após ser desligado, independentemente do que você permitir. Esses comandos estão listados em `denied_opcodes` em `app/src/crates/bt-host/src/chips.rs` (por enquanto, o BCCMD da CSR).
- O modo bootloader está ativado desde o início, então fechar o adaptador depois não envia nenhum HCI Reset.
- O firmware carregado na RAM de um chip some quando o adaptador é desconectado e reconectado.

## Etapa 4: Escrever o carregador {#step-4-write-the-loader}

Daqui em diante, os caminhos são relativos à raiz do repositório. Três crates são importantes:

| Crate (pacote) | Pasta | O que contém |
|:--|:--|:--|
| `bt-host` | `app/src/crates/bt-host` | O host Bluetooth: carregadores, a sondagem, a detecção de chips |
| `bluecaster-core` (biblioteca) | `app/src/crates/core` | Configurações e adaptadores: qual carregador é executado |
| `bluecaster-core-exe` | `app/src/core` | O executável do serviço (`bluecaster-core.exe`): as solicitações da janela, as notas dos adaptadores |

Os dois últimos têm "core" no nome. O `cargo -p` aceita os nomes de pacote acima.

Um carregador é uma máquina de estados sem E/S própria:

- O carregador recebe os eventos do controlador Bluetooth, os resultados das próprias solicitações USB e o disparo do próprio temporizador.
- O carregador retorna **ações** que o aplicativo executa.
- Assim, o carregador pode ser testado sem o chip, e os detalhes de USB e de threads ficam fora dele.

1. Copie `app/src/crates/bt-host/src/bringup/sample.rs` para `app/src/crates/bt-host/src/<vendor>.rs` (por exemplo, `mediatek.rs`). O exemplo é um carregador completo para um chip fictício, com os testes dele.
2. Adicione `pub mod <vendor>;` a `app/src/crates/bt-host/src/lib.rs`, em ordem alfabética com os outros módulos.
3. Mantenha os nomes: o tipo é `Loader` (usado como `<vendor>::Loader`), e `vendor()` retorna o nome do fabricante. Mantenha os testes no arquivo, como o exemplo faz.
4. Substitua tudo o que o exemplo marca como "made up" pelo que as etapas 2 e 3 mostraram: a verificação de versão, a solicitação USB, o nome do arquivo, o comando de download e como ele é confirmado, e como o firmware é iniciado.
5. Reescreva o comentário do módulo no início: do que o chip precisa, as etapas em ordem e de onde vem cada informação (a sua captura do driver do Windows, documentação do fabricante, relatórios de sondagem). Não cite o código-fonte de outros drivers como origem de uma etapa.

### A interface {#the-interface}

Tudo está em `app/src/crates/bt-host/src/bringup.rs`.

| Método de `ChipLoader` | Quando é chamado |
|:--|:--|
| `vendor()` | Para as linhas do registro ("MediaTek") |
| `start()` | Uma vez, com o adaptador aberto, antes da inicialização HCI |
| `on_event(event)` | Para cada evento HCI: código, comprimento, parâmetros |
| `on_control(result)` | Com o resultado do último `UsbControl`: os bytes lidos, ou o motivo da falha |
| `on_timeout()` | Quando o temporizador do último `Timer` expira |
| `missing_file_hint(file)` | Para o registro, quando o carregador termina com `MissingFile`: o que colocar e onde ("x.bin from linux-firmware (mediatek/)") |
| `step()`, `progress()` | Após cada lote de ações: o nome da etapa ("download") e quanto já avançou (comandos enviados em relação ao total), para a tela Adaptadores enquanto o adaptador inicia |

Depois de `Done`, o aplicativo descarta o carregador: uma resposta atrasada nunca chega a ele.

| `Action` | O que faz |
|:--|:--|
| `Command(bytes)` | Envia um comando HCI (opcode, comprimento, parâmetros) pelo pipe de controle; fica registrado na captura HCI |
| `BulkCommand(bytes)` | Envia um comando, com os mesmos bytes de `Command`, pelo pipe bulk OUT, onde alguns bootloaders recebem o firmware |
| `UsbControl(request)` | Uma transferência de controle pelo pipe padrão (registradores do fabricante); é executada imediatamente, e `on_control` recebe o resultado antes da próxima ação. Fica registrada na captura HCI como uma nota |
| `Bootloader(on)` | Para um chip cujo carregador responde pelo pipe bulk IN, ou que não deve receber um HCI Reset (alguns travam com ele); veja os padrões. Um chip com ROM que responde ao HCI normalmente não precisa disso |
| `Timer(ms)` | Inicia ou reinicia o único temporizador do carregador |
| `Done(Ok(outcome))` | Concluído: a inicialização HCI vem em seguida. `AlreadyRunning`, `Loaded { firmware, detail }`, `Rom` (`Probed` é exclusivo da sondagem) |
| `Done(Err(error))` | O adaptador não pode ser usado: `MissingFile(name)`, `BadFile { file, why }`, `Command { opcode, status }`, `Timeout(step)`, `Rejected(code)`, `BadVersion`, `UnsupportedVariant(v)`, `Unsupported(why)`, `Host(why)` |

Funções auxiliares, para que o carregador não precise interpretar bytes manualmente:

- `hci_command(opcode, params)` monta um comando.
- `parse_event(event)` retorna um destes:
  - `HciEvent::Complete { opcode, status, ret }` (os parâmetros de retorno depois do status)
  - `Status { opcode, status }`
  - `Vendor(params)` (evento 0xFF)
  - `Other { code, params }` (qualquer outro código, inclusive um próprio do fabricante, como 0xE4)

**Arquivos de firmware**: o carregador recebe um `FileReader` e pede a ele um arquivo pelo **nome, sem pasta** (`"BT_RAM_CODE_MT7961_1_2_hdr.bin"`). O aplicativo procura em dois lugares, como o linux-firmware os organiza:

- a pasta de firmware (`%APPDATA%\BlueCaster\firmware`)
- a subpasta do fabricante dentro dela (`firmware\mediatek\`). A etapa 6 define essa subpasta.

### Padrões {#patterns}

O exemplo mostra cada um destes padrões; remova o que o seu chip não precisar.

#### Confirmações {#acknowledgments}

- **Um comando, uma confirmação**: envie, inicie o temporizador e, no estado de espera, aceite apenas a confirmação desse opcode. Ou seja, um Command Complete, ou um Command Status com status 0 para um comando cujo resultado chega depois. Ignore todo o resto, para que uma resposta atrasada não faça o carregador avançar.
- **Confirmado por um evento do fabricante**: alguns chips respondem a cada parte do firmware com um evento próprio em vez de um Command Complete.
  - Aguarde apenas esse evento (o código e os parâmetros que o identificam).
  - Nesse estado, ignore um Command Complete ou um Command Status com status 0 desse comando, mas termine mesmo assim se qualquer um dos dois trouxer um status de erro.
  - O exemplo trata um Command Complete e um Command Status como a mesma confirmação. Por isso, para este padrão, o `on_event` dele precisa de um `match` sobre o estado e o evento.
- **Um comando respondido duas vezes** (uma confirmação e depois um evento do fabricante, como "firmware iniciado"): use dois estados, o segundo com o próprio temporizador. Os estados `Launching` e `Starting` do exemplo fazem isso. Quando o evento traz um código de resultado, um código de erro encerra o carregador com `Rejected(code)`.
- **Um status de erro** em um Command Complete ou Command Status encerra o carregador com `Command { opcode, status }`.

#### Arquivos {#files}

- **Vários arquivos** (um patch e depois uma configuração): carregue e verifique todos antes de enviar qualquer um, e envie-os em ordem. Informe o último em `Loaded { firmware, .. }`; as linhas do registro informam os demais.
- **Verifique o arquivo primeiro**: interprete e verifique o arquivo inteiro antes de enviar qualquer parte dele (`BadFile` com o motivo), e informe exatamente qual arquivo está faltando.

#### Temporização e estado {#timing-and-state}

- **Uma pausa intencional** (o driver espera 100 ms antes da próxima etapa): adicione um estado para a pausa e envie `Timer(100)`. Nesse estado, `on_timeout` envia a próxima etapa em vez de falhar. Nos testes, `SimRun::timeouts` também conta essas pausas.
- **Modo bootloader**: envie `Bootloader(true)` antes do primeiro comando, até mesmo antes da verificação de versão.
  - Em caso de sucesso (`Loaded` e também `AlreadyRunning`), envie `Bootloader(false)` logo antes de `Done`, para que a inicialização HCI funcione normalmente.
  - Após uma falha, deixe o modo bootloader ativado, porque o chip ainda está no bootloader.
  - A função `finish()` do exemplo faz isso.
- **Já em execução**: quando a versão ou um registrador mostra o firmware operacional, termine imediatamente com `AlreadyRunning`. O adaptador mantém o firmware até perder a alimentação, e um segundo download pode falhar.
- **Somente o seu chip**: quando o carregador cobre apenas alguns chips de um fabricante, verifique se o adaptador é um deles antes de enviar qualquer coisa. Use o próprio registrador de ID do chip, ou os IDs USB com `ControlRequest::device_descriptor()`. Caso contrário, termine com `Unsupported`.

#### Registro e limites {#logging-and-limits}

- **Registre** com nível `info` o que você descobrir sobre o chip (ID do chip, versão da ROM, o arquivo escolhido). São essas linhas que aparecem nos relatórios.
- Nunca grave na memória flash ou OTP do chip, e leia arquivos apenas pelo `FileReader`.

## Etapa 5: Testar com um controlador simulado {#step-5-test-it-against-a-simulated-controller}

Os testes usam `app/src/crates/bt-host/src/bringup/sim.rs`.

1. Escreva um pequeno chip simulado (`impl SimController`). O chip simulado responde aos comandos e às transferências de controle como o chip real respondeu na sua captura. Responda aos comandos bulk em `bulk_command`.
2. `sim::run(&mut loader, &mut chip)` executa o carregador exatamente como o aplicativo faz, incluindo o temporizador.
3. Verifique o resultado (`SimRun`). Ele contém:
   - o desfecho
   - cada comando enviado, com o seu pipe (`commands[i].bulk`)
   - cada transferência de controle
   - o modo bootloader no final (`bootloader`)
   - quantas vezes o temporizador expirou

`sim::command_complete`, `command_status`, `vendor_event`, `event` (qualquer código), `opcode` e `params` montam e leem os bytes.

Cubra pelo menos, como o exemplo faz:

- o download completo, verificando os comandos enviados (quantidade, ordem, tamanhos, pipe)
- o modo bootloader no final de cada caso, se o carregador o usar
- o firmware já em execução
- um arquivo ausente e um arquivo corrompido (sem enviar nada dele)
- um comando rejeitado (status de erro), um controlador que não responde (tempo limite esgotado) e cada espera que possa esgotar o tempo
- uma transferência USB com falha, se o carregador usar alguma

Bytes copiados da sua captura são os melhores dados de teste. Execute os testes com:

```bat
cargo test -p bt-host
```

## Etapa 6: Integrar ao aplicativo {#step-6-hook-it-into-the-app}

Estes são todos os arquivos a alterar, tanto para um fabricante já listado como não compatível (MediaTek, Qualcomm) quanto para um novo.

- Para um fabricante novo, o compilador aponta os `match` que precisam da nova variante.
- Para todo o resto, incluindo todas as alterações de um fabricante já listado, só esta lista ajuda.

### Um chip ou o fabricante inteiro? {#one-chip-or-the-whole-vendor}

Um carregador geralmente cobre apenas alguns chips de um fabricante (o MT7921, mas não o MT7925). Nesse caso, só esses chips podem deixar de ser "unsupported":

- Liste os VID:PIDs deles em `LOADER_CHIPS` em `app/src/crates/bt-host/src/chips.rs` e deixe o fabricante em `listed_chips_only()`.
- `chips::chip_supported(vendor, vid, pid)` e `chip_support_tag()` passam então a responder por adaptador.
- Essas respostas determinam: a etiqueta no nome do adaptador, a nota do adaptador na tela **Adaptadores**, se essa tela oferece o WinUSB e o aviso de "não implementado".

Remova um fabricante de `listed_chips_only()` somente para um carregador que cubra todos os chips dele (como o da Intel).

{: .note }
Mantenha as quebras de linha de cada arquivo: alguns arquivos-fonte usam CRLF, outros LF. Alguns editores e o `sed -i` no Git Bash as reescrevem sem avisar, e o `cargo fmt` não as restaura. O `git diff --stat` revela isso: um arquivo que você alterou em poucos lugares aparece com todas as linhas alteradas. Nesse caso, converta o arquivo de volta (por exemplo, com o seletor de fim de linha na barra de status do VS Code) antes de fazer o commit.

### Detecção {#detection}

Em `app/src/crates/bt-host/src/chips.rs`:

1. `ChipVendor`: um fabricante novo recebe uma variante (com uma linha de documentação) e um braço em `name()`. Para qualquer fabricante, atualize o comentário de documentação do enum (quais fabricantes têm carregador) e a linha de documentação da variante ("not supported").
2. Alguns chips: os VID:PIDs deles em `LOADER_CHIPS`, e um teste no módulo do carregador garantindo que a verificação de chip do próprio carregador (ID do chip, versão) aceita exatamente o que essas entradas indicam. O fabricante inteiro: remova-o de `listed_chips_only()`.
3. `vendor_for_usb()`: os VIDs USB do fabricante.
   - Um VID que outros fabricantes também usam deve ser verificado como `VID if pid == PID`, nunca o VID inteiro. Isso vale para módulos de notebook com o VID do fabricante do módulo (AzureWave 0x13D3, Foxconn 0x0489) e para VIDs compartilhados, como pid.codes 0x1209.
   - Cada VID listado aqui também faz `is_bluetooth_vendor_vid` tratar os dispositivos desse fabricante como adaptadores Bluetooth.
   - Um VID:PID que está na tabela Realtek do BTstack ou em `OEM_TABLE` (ambas em `resolve_realtek_pid` deste arquivo) é tratado como Realtek antes de `vendor_for_usb` ser consultada. Verifique se o seu não está em nenhuma das duas.
4. `company_name()`: o ID de empresa do Bluetooth SIG retornado por Read Local Version, se ainda não estiver lá.
5. Testes: `app/src/crates/bt-host/tests/chips.rs` (os VID:PIDs e a etiqueta).

### Abrir o adaptador {#opening-the-adapter}

- Dispositivos da classe Bluetooth (classe E0/01/01) abrem sem alterações.
- Um chip que informa uma classe do fabricante (FF) na ROM também precisa dos seus VID:PIDs em `BUILTIN_VENDOR_CLASS` em `app/src/crates/core/src/adapter.rs`. A linha `usb.interfaces` do relatório de sondagem mostra a classe.

### Iniciar o carregador {#starting-the-loader}

Siga o modelo da Intel (procure por `intel_loader`):

6. `app/src/crates/bt-host/src/lib.rs`:
   - Adicione um campo em `HostConfig` como `intel_loader`, com o valor padrão em `HostConfig::new`, a desestruturação em `BtHost::launch` e a linha de depuração.
   - Adicione a ramificação em `BtHost::launch` que instala o transporte e chama a função de inicialização do aplicativo em vez de `setup_hci_and_power_on`. Use a ramificação somente quando não estiver em H4 (`&& !tcp`, como a da Intel): o controlador do emulador não é um chip real.
   - Só um carregador é executado por inicialização. Quando os sinalizadores de dois fabricantes estão definidos (os dois adaptadores com WinUSB), a primeira ramificação prevalece, então teste apenas com o seu adaptador no WinUSB.
7. `app/src/crates/bt-host/src/app.rs`: uma função `start_<vendor>_loader` como `start_intel_loader` (com `use crate::<vendor>;`). Essa função passa ao carregador `read_firmware_file(&dir, "<vendor>", name)` (o nome da subpasta como no linux-firmware) e chama `start_loader`.
8. `app/src/crates/core/src/adapter.rs`, `configure()`:
   - Defina o campo quando um adaptador do fabricante com `chips::chip_supported(a.vendor, a.device.vid, a.device.pid)` estiver no WinUSB e não estiver em uso (como `config.intel_loader`, com o registro "in use by another program" da Intel para os demais).
   - Adicione o campo à linha de depuração `adapter:` dessa função.
   - O aviso "firmware loading for this chip is not implemented" logo abaixo já segue `chip_supported`.
9. `app/src/crates/core/src/service.rs`, `host_config()`: adicione o campo à linha de depuração.

### O que a janela mostra {#what-the-window-shows}

10. `app/src/core/src/state.rs`, `vendor_note()`: um braço com uma nova chave `firmware.vendor_<vendor>`, retirado do braço `MediaTek | Qualcomm`, e o teste correspondente.
    - Antes desse braço, a função retorna `firmware.vendor_unsupported` para os chips que `chip_supported` rejeita, então os demais chips do fabricante mantêm essa nota.
    - A tela **Adaptadores** oferece o WinUSB a todo adaptador cuja nota não seja `firmware.vendor_unsupported`.
11. `app/lang/*.json` (todos os 12 idiomas, na mesma linha em cada um): a nova chave, como a da Intel ("Intel adapter. …").
    - Onde o texto citar um botão ou uma pasta, use as palavras desse idioma no mesmo arquivo (o botão da pasta de firmware é `firmware.open_folder`).
    - O fabricante inteiro: remova o nome dele de `firmware.vendor_unsupported`.
    - Alguns chips: deixe o nome ali, porque os demais chips do fabricante continuam mostrando esse texto.
12. `app/src/crates/ui-model/src/links.rs`: a página de firmware do fabricante (em `LINKS`, `firmware_url()` e `vendor_firmware_url()`, como a pasta da Intel no linux-firmware), para que a tela **Adaptadores** mostre onde obter os arquivos. Adicione testes no mesmo arquivo.
    - A tela **Adaptadores** mostra a página apenas para adaptadores cuja nota não seja `firmware.vendor_unsupported`, então os demais chips do fabricante não a recebem.

### Documentação {#docs}

13. A tabela de chips em `docs/setup.md` e `docs/*/setup.md` (todos os idiomas): adicione uma linha como a da Intel.
    - A linha cita os chips que cobre, os arquivos de firmware e onde eles devem ficar: a pasta de firmware (`%APPDATA%\BlueCaster\firmware`) ou a subpasta `<vendor>` dela.
    - Cite os botões da janela como estão no `app/lang/*.json` de cada idioma: `ui.nav.adapter` para a tela Adaptadores, `firmware.open_folder` para o botão que abre essa pasta.
    - O fabricante inteiro: remova-o da linha "Not supported". Alguns chips: mantenha o fabricante ali e cite os chips que continuam sem suporte.
    - Adicione o fabricante à frase no início da seção Firmware ("Os adaptadores Intel, MediaTek MT79xx, Qualcomm e Broadcom podem precisar de arquivos de firmware próprios").
14. [Hardware verificado](hardware) (`docs/hardware.md`), assim que alguém tiver usado o adaptador.
15. A introdução desta página (`docs/chip-support.md`, todos os idiomas), que cita os fabricantes sem carregador (alguns chips: "the other <vendor> chips").

## Etapa 7: Testar no adaptador {#step-7-try-it-on-the-adapter}

1. Compile na raiz do repositório: `cargo build --release -p bluecaster-core-exe`.
2. Feche o aplicativo instalado (pelo ícone na área de notificação).
3. Execute o núcleo pela linha de comando com uma captura HCI:

   ```bat
   target\release\bluecaster-core.exe --cli -u 0e8d:7961 --scan 5 --hci-capture loader.pklg
   ```

4. Leia o registro: ele mostra cada etapa. O `loader.pklg` abre no Wireshark com cada comando, evento e transferência de controle em ordem.
5. Desconecte o adaptador (ou desligue o computador) e tente de novo. O download precisa funcionar com o chip frio e não fazer nada quando o firmware já estiver em execução.

{: .note }
Com vários adaptadores no WinUSB, o BlueCaster prefere um Realtek e aplica a configuração de chip dele, mesmo com `-u`. Defina **Adaptadores > Chip Bluetooth** como **Não Realtek**, ou teste apenas com o seu adaptador no WinUSB.

Depois, teste com a janela:

- Transmita para fones de ouvido por um tempo.
- Verifique se tanto **Reiniciar Bluetooth** quanto desconectar e reconectar o adaptador fazem o adaptador voltar a funcionar.
- Enquanto o adaptador inicia, a tela **Adaptadores** mostra o estado do carregador abaixo do status do Bluetooth ("carregando 42%", ou uma falha). No modo de desenvolvedor, o estado continua visível depois que o adaptador fica pronto, com os nomes do seu `step()` e o resultado.

## Etapa 8: Abrir o pull request {#step-8-open-the-pull-request}

Antes de abri-lo, execute estas verificações na raiz do repositório (veja [Compilação](building) para preparar o ambiente). O `cargo test` também verifica a sua alteração em `links.rs` da etapa 6 (item 12).

```bat
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
python tools/check_lang.py
```

O `pwsh ./build.ps1 -Test` executa tudo.

- O Clippy também verifica nomes: uma variante de `State` chamada `PatchState` falha em `enum_variant_names`; chame-a de `Patch`.
- O `check_lang.py` pode informar "long hints left" que já existiam antes da sua alteração. Só os erros e as chaves ausentes são de sua responsabilidade.
- Outros lugares mencionam de passagem a MediaTek ou a Qualcomm como não compatíveis (os testes da interface, comentários em `view/adapter.rs` e `probe.rs`, a opção "Não Realtek"). Deixe-os como estão.

No pull request:

- Use como base o branch `develop-v*` atual.
- Informe quais adaptadores você testou (produto, VID:PID, chip), com partida a frio e a quente, e anexe um relatório de sondagem e a captura HCI de um download.
- Informe de onde vêm as informações do carregador.
