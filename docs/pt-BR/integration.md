---
title: Integração (IPC)
layout: default
parent: Início
nav_order: 2.7
---

# Integração (IPC)
{: .no_toc }

Uma ferramenta de terceiros pode se comunicar com o núcleo do BlueCaster para:

- mostrar o estado da transmissão
- iniciar e parar perfis
- ajustar o volume
- acessar os serviços próprios dos fones pela conexão Bluetooth do BlueCaster

As ferramentas que fazem isso estão listadas em [Funciona com](works-with).

{: .warning }
> O protocolo ainda pode mudar entre versões. A referência oficial é [`app/src/crates/ipc/src/protocol.rs`](https://github.com/SeiyaFunaokaJP/BlueCaster/blob/main/app/src/crates/ipc/src/protocol.rs), junto com os tipos TypeScript gerados a partir dele em [`app/src/crates/ipc/bindings`](https://github.com/SeiyaFunaokaJP/BlueCaster/tree/main/app/src/crates/ipc/bindings). Esta página explica como usá-los, mas não lista todos os campos.

## Conteúdo
{: .no_toc .text-delta }

1. TOC
{:toc}

## Conexão {#connecting}

O núcleo (`bluecaster-core.exe`) roda sempre que o BlueCaster está em execução, mesmo com a janela fechada. O núcleo escuta em um pipe nomeado próprio do usuário que o executa:

```
\\.\pipe\bluecaster-<user SID>
```

- `<user SID>` é o SID do usuário conectado em formato de texto (`S-1-5-21-...`). Você pode obtê-lo, por exemplo, com `whoami /user`.
- Cada usuário tem seu próprio núcleo e seu próprio pipe. A DACL do pipe só dá acesso a esse usuário, e clientes remotos são recusados.
- O pipe funciona no modo de bytes.
- Vários clientes podem se conectar ao mesmo tempo (a janela do BlueCaster é um deles). Todos os clientes recebem o mesmo estado e os mesmos eventos.
- Para saber se o núcleo está em execução, procure o pipe, não o mutex do núcleo. Se o pipe não existir, o núcleo não está em execução.
- Builds de desenvolvimento iniciados com `BLUECASTER_INSTANCE=<name>` escutam em `\\.\pipe\bluecaster-<SID>-<name>`, para que possam ser executados junto com a versão instalada.

{: .note }
Até a versão 2.0.x, o pipe se chamava `\\.\pipe\a2dpwb-<user SID>`. O BlueCaster 3.0.0 atende **os dois** nomes e continuará atendendo o nome antigo por pelo menos 6 meses após a 3.0.0. Um cliente deve tentar primeiro `bluecaster-<user SID>` e, se não existir, usar o nome antigo. A versão do protocolo continua sendo 1.

### O pipe do serviço {#the-service-pipe}

O serviço do BlueCaster é um protótipo do modo de desenvolvedor que permite usar teclados e mouses Bluetooth na tela de entrada. Em um PC com o serviço instalado, o núcleo é executado como um serviço do Windows. Nesse caso, o pipe de cada usuário não existe. Em vez disso, o núcleo atende um único pipe para todos os usuários:

```
\\.\pipe\bluecaster-service
```

#### Localizar e abrir o pipe {#finding-and-opening-the-pipe}

- Tente primeiro `bluecaster-<user SID>` e depois `bluecaster-service`.
- O serviço não atende nenhum pipe com o nome antigo.
- Os quadros, o handshake e as solicitações são iguais nos dois pipes.
- Abra o pipe apenas com `GENERIC_READ | FILE_WRITE_DATA`. Para alterar o modo do pipe, adicione `FILE_WRITE_ATTRIBUTES`.

{: .warning }
O pipe do serviço recusa clientes que pedem `GENERIC_WRITE`, porque esse acesso inclui criar outra instância do pipe (`FILE_CREATE_PIPE_INSTANCE`). No Python, `open(..., "r+b")` pede `GENERIC_WRITE`, então use `CreateFileW` (por exemplo, via `ctypes`).

#### Verificar o servidor {#checking-the-server}

Para confirmar que o servidor é realmente o BlueCaster, compare o ID do processo servidor do pipe (`GetNamedPipeServerProcessId`) com o ID do processo do serviço `BlueCaster` (`QueryServiceStatusEx`). Enquanto o serviço está parado, outro programa pode criar um pipe com esse nome.

#### Solicitações que se comportam de outra forma {#requests-that-behave-differently}

| Erro | Quando | O que fazer |
|:--|:--|:--|
| `ipc.needs_admin` | Solicitações que alteram o PC inteiro, como o modo de desenvolvedor, os drivers do adaptador ou a adição de teclados e mouses. Uma ferramenta não pode conceder a aprovação de administrador | Peça ao usuário que faça a alteração na janela do BlueCaster. A janela solicita a aprovação ao Windows |
| `ipc.not_in_service` | Algumas solicitações, quando o núcleo é executado como serviço. `app.quit` é uma delas, porque o serviço precisa continuar em execução para os teclados e mouses | Use `app.close`. `app.close` interrompe a transmissão e fecha a janela e o ícone do BlueCaster na área de notificação |

### Quadros {#frames}

Cada mensagem, nas duas direções, é um quadro:

1. o tamanho do JSON como **u32 little-endian**
2. o JSON (UTF-8)

Quadros com mais de 4 MiB são recusados.

### Handshake {#handshake}

1. O cliente envia `hello` em até 5 segundos após se conectar:
   ```json
   {"type": "hello", "protocol": 1, "client": "mytool/1.2.0"}
   ```
   `client` é qualquer nome e versão que você escolher. O nome aparece no registro do núcleo.
2. O núcleo responde com `welcome`, ou com `reject` e fecha o pipe (versão de protocolo errada ou nenhum hello):
   ```json
   {"type": "welcome", "protocol": 1, "server": "bluecaster-core/2.0.2-beta.12", "features": ["rfcomm"]}
   {"type": "reject", "reason": "protocol 2 not supported (core speaks 1)"}
   ```
3. O núcleo envia um `snapshot` com todo o seu estado e, depois, `event`s.

A versão do protocolo precisa corresponder exatamente. Acréscimos compatíveis com versões anteriores são anunciados em `features` (consulte [Compatibilidade](#compatibility)).

```mermaid
sequenceDiagram
    participant C as Cliente
    participant B as bluecaster-core
    C->>B: hello (protocol 1)
    alt o protocolo corresponde
        B-->>C: welcome (features)
        B-->>C: snapshot (estado completo, rev)
        loop Enquanto conectado, em qualquer ordem
            B-->>C: event (rev + 1)
            C->>B: request (id)
            B-->>C: response (mesmo id)
        end
        B-->>C: bye (o núcleo é encerrado)
    else protocolo errado, ou nenhum hello em 5 s
        B-->>C: reject, pipe fechado
    end
```

## Estado e eventos {#state-and-events}

```json
{"type": "snapshot", "rev": 41, "state": {"adapter": {...}, "devices": [...], "stream": {...}, "profiles": [...], "active_profile": "WH-1000XM5", "settings": {...}, ...}}
{"type": "event", "rev": 42, "event": {"kind": "stream", "value": {"state": "streaming", "profile": "WH-1000XM5", "info": {"codec": "ldac", "bitrate_kbps": 990, ...}, "volume": 80, ...}}}
```

O cliente não precisa manter um estado próprio. Basta guardar o último snapshot e aplicar cada evento a ele. Cada evento de estado **substitui uma parte inteira** do snapshot:

| `kind` do evento | Substitui |
|:--|:--|
| `adapter` | `adapter` |
| `devices` | `devices` |
| `scanning`, `le_scanning` | `scanning`, `le_scanning` |
| `stream` | `stream` (estado, mensagem, perfil, informações do codec, volume, bateria) |
| `profiles` | `profiles` e `active_profile` |
| `settings` | `settings` |
| `update` | `update` |
| `capture` | `capture` |
| `v1_running`, `verbose`, `crashes` | o campo com esse nome |

- `stream.state` é um destes valores: `idle`, `connecting`, `streaming`, `reconnecting`, `error`.
- `stream.message` informa o motivo na forma de uma [chave de mensagem](#errors-and-messages).
- Todos os clientes recebem os eventos de estado sem precisar se inscrever.
- Um evento só é enviado quando algo muda, então uma conexão pode ficar sem receber nada por muito tempo.

### O adaptador ativo {#the-active-adapter}

`adapter.active` é o adaptador USB que o BlueCaster está usando. O campo fica `null` enquanto nenhum adaptador está aberto: antes da primeira busca ou conexão, e enquanto o Bluetooth reinicia.

```json
"active": {"display_name": "RTL8761BU (0x2357:0x0604)", "windows_name": "TP-Link UB500 Adapter", "vid": 9047, "pid": 1540, "vendor": "Realtek", "chip": "RTL8761BU", "bt_version": "5.1"}
```

- `vid` e `pid` são números.
- `windows_name`, `chip` e `bt_version` podem ser `null`.
- `chip` só é identificado em adaptadores Realtek.

### Revisões {#revisions}

- Cada evento de estado traz a revisão seguinte (`rev` + 1).
- Um salto na numeração significa que um evento foi perdido: envie `state.snapshot` para receber um snapshot novo.
- Se um cliente ler devagar demais, o núcleo também envia a esse cliente um novo `snapshot` por conta própria.
- Eventos que não são de estado (`link`, `log`, `receiver`, `rfcomm_data`, `rfcomm_closed`, `media_button`) trazem a revisão atual e não a avançam.

Ao ser encerrado, o núcleo envia o evento `bye` e fecha o pipe.

## Solicitações {#requests}

```json
{"type": "request", "id": 7, "method": "stream.start", "params": {"profile": "WH-1000XM5"}}
{"type": "response", "id": 7, "result": null, "error": null}
```

- `id` é qualquer número escolhido pelo cliente. A resposta traz o mesmo `id`.
- As solicitações são executadas em paralelo, então as respostas podem chegar em outra ordem.
- `params` é omitido nos métodos sem parâmetros.
- Uma solicitação que altera o estado é respondida quando a alteração termina. A alteração também chega como evento.
- Os clientes devem mostrar o estado a partir dos eventos, não da resposta.

### Erros e mensagens {#errors-and-messages}

```json
{"type": "response", "id": 8, "result": null, "error": {"code": "rfcomm.not_connected", "message": {"key": "ipc.error.rfcomm_not_connected", "args": []}}}
```

- `code` é destinado a programas (`adapter.driver_missing`, `app.streaming`, ...).
- `message` é uma chave de tradução dos arquivos de idioma do BlueCaster ([`app/lang`](https://github.com/SeiyaFunaokaJP/BlueCaster/tree/main/app/lang)) com argumentos no estilo printf, como os textos de status no estado.
- Uma ferramenta pode procurar a chave nesses arquivos ou mostrar um texto próprio para o código.

### Métodos {#methods}

Métodos para ferramentas:

| Método | Parâmetros | Resultado |
|:--|:--|:--|
| `state.snapshot` | -- | `Snapshot` |
| `stream.start` | `profile` | `null`; primeiro interrompe qualquer transmissão em andamento |
| `stream.stop` | -- | `null` |
| `stream.set_volume` | `volume` (volume absoluto AVRCP 0-127) | `null` |
| `stream.volume_step` | `delta` (de -127 a 127) | o novo volume; consulte [Controles rápidos](#quick-controls) |
| `profile.set_active` | `name` | `null` |
| `profile.set_headset_mic` | `name` (opcional), `mode` (`off`, `auto`, `on`) | `null`; consulte [Controles rápidos](#quick-controls) |
| `profile.set_mic_muted` | `name` (opcional), `muted` (bool) | `null`; consulte [Controles rápidos](#quick-controls) |
| `profile.set_media_eq` | `name` (opcional), `enabled` (bool) | `null`; consulte [Controles rápidos](#quick-controls) |
| `device.scan` | `seconds` (3-600) | `Device[]`, também como o evento `devices` |
| `device.scan_stop` | -- | `null`; em seguida, o `device.scan` em andamento retorna |
| `audio.devices` | -- | `AudioDevice[]` (fontes de captura) |
| `diag.subscribe` | `logs` (nível ou `null`), `link` (bool), `receiver` (bool, opcional) | `null`; ativa ou desativa os eventos `log` / `link` / `receiver` nesta conexão |
| `diag.info` | `{"mask": bool}` (opcional) | `DiagInfo` (o texto de "Copiar diagnóstico") |
| `rfcomm.open`, `rfcomm.send`, `rfcomm.close` | consulte [Passagem direta RFCOMM](#rfcomm-passthrough) | |

{: .note }
Envie sempre `logs` e `link` em cada `diag.subscribe`. Cada chamada define os dois valores, então omitir `logs` desativa os eventos de registro.

Para alterar uma única configuração, use os [controles rápidos](#quick-controls) em vez de `profile.save` ou `settings.set`.

#### Use com cuidado {#use-with-care}

A janela do BlueCaster usa estes métodos. Uma ferramenta só deve usá-los com cuidado:

- `profile.save` / `profile.delete`
- `settings.set`: substitui **todas** as configurações. Envie o `settings` mais recente com a sua alteração, nunca um objeto parcial.
- `device.forget` / `device.rename`
- `adapter.*`:
  - `adapter.assign_winusb` e `adapter.restore_driver` mostram um aviso do UAC.
  - `adapter.probe` e `adapter.run_script`, as ferramentas de chip do modo de desenvolvedor, param a pilha Bluetooth.
- `app.quit`

#### Métodos exclusivos da janela {#window-only-methods}

Estes métodos atendem às telas da própria janela e podem mudar sem aviso:

- `stream.start_custom`
- os demais métodos `device.*` (`device.import_windows_pairings` mostra um aviso do UAC)
- `audio.apps`, `audio.input_devices`, `audio.mixer` / `audio.mixer_set`
- os métodos `diag.*` além dos dois acima
- `receiver.*` e `app.*`

A lista completa, com parâmetros e resultados, é o enum `Method` em `protocol.rs`.

## Passagem direta RFCOMM {#rfcomm-passthrough}

Disponível quando `welcome.features` contém `"rfcomm"` (2.0.2-beta.10 e posteriores). A passagem direta permite que uma ferramenta acesse os serviços RFCOMM próprios dos fones (apps de controle do fabricante: bateria, controle de ruído, EQ) pela conexão que o BlueCaster já mantém. O próprio Windows não enxerga os fones conectados pelo BlueCaster.

### Abrir um canal {#opening-a-channel}

`rfcomm.open {address, uuid}` → `{channel_id, mtu}`

- `address` precisa ser o dispositivo que está recebendo a transmissão. O núcleo nunca se conecta nem faz pareamento para isso (`rfcomm.not_connected`).
- `uuid` é um UUID completo de 128 bits ou um `"xxxx"` de 16 bits relativo ao UUID base do Bluetooth.
- A resposta chega em até 20 s, mesmo quando a solicitação espera na fila atrás de outras aberturas. Por isso, aguarde pelo menos 25 s.
- Erros: `rfcomm.not_connected`, `rfcomm.service_not_found`, `rfcomm.service_reserved`, `rfcomm.open_failed`, `rfcomm.busy`.
- Os serviços de headset e viva-voz (`1108`, `1112`, `111E`, `111F`) são recusados com `rfcomm.service_reserved`, em qualquer uma das duas formas de UUID. O BlueCaster usa esses serviços para o microfone do headset.
- A passagem direta precisa de uma conexão Classic (A2DP). Para um dispositivo conectado via LE Audio, `rfcomm.open` sempre retorna `rfcomm.not_connected`.
- Muitos fones aceitam só um cliente no serviço de controle. Assim que um cliente abre um canal para os fones, o BlueCaster fecha o próprio canal de controle. O BlueCaster reabre esse canal quando a conexão do cliente com o pipe termina.
- Enquanto o cliente controla os fones, o BlueCaster mostra as configurações de controle de ruído, equalizador e multiponto que os fones informam ao cliente. Os usuários não podem alterá-las no BlueCaster.

### Enviar e receber {#sending-and-receiving}

`rfcomm.send {channel_id, data}` → `null`

- `data` é base64 (padrão, com preenchimento), com no máximo 64 KiB por solicitação.
- O núcleo envia os dados em quadros de no máximo `mtu`, na ordem das solicitações.
- Erros: `rfcomm.no_channel`, `rfcomm.busy` (fila cheia, nada enviado), `rfcomm.timeout` (não é possível saber se os dados foram enviados: não repita o envio, reabra o canal).
- Os dados recebidos chegam como eventos `rfcomm_data` `{channel_id, data}`, somente na conexão que abriu o canal.

{: .warning }
Envie grandes volumes de dados devagar, por exemplo durante uma atualização de firmware. O canal compartilha a conexão de rádio com o áudio, e gravações rápidas em massa podem causar cortes.

### Fechar um canal {#closing-a-channel}

`rfcomm.close {channel_id}` → `null`, depois que os dados enviados antes do fechamento forem transmitidos. Nenhum `rfcomm_closed` é enviado em seguida.

Um canal também é fechado quando a conexão com o pipe termina ou quando chega um evento `rfcomm_closed` `{channel_id, reason}`:

| `reason` | Significado |
|:--|:--|
| `remote` | O dispositivo fechou o canal, ou a conexão caiu |
| `disconnected` | A conexão A2DP terminou |
| `stopped` | A pilha Bluetooth parou |
| `overflow` | O cliente deixou mais de 1 MiB de dados recebidos sem ler |

## Botões dos fones {#headphone-buttons}

Disponível quando `welcome.features` contém `"media_button"`. Todos os clientes recebem um evento `media_button` quando um botão dos fones é pressionado ou solto. Não é preciso se inscrever.

```json
{"type": "event", "rev": 42, "event": {"kind": "media_button", "value": {"button": "play", "pressed": true, "le_audio": false}}}
```

| Campo | Valor |
|:--|:--|
| `button` | Um destes: `play`, `pause`, `stop`, `next`, `previous`, `fast_forward`, `rewind`, `volume_up`, `volume_down`, `mute`. Outros botões não são informados |
| `pressed` | `true` quando o botão é pressionado, `false` quando é solto. Fones LE Audio informam apenas o pressionamento |
| `le_audio` | `true` quando o evento veio de fones LE Audio |

- Os fones enviam `play` ou `pause` conforme acreditam que há áudio tocando ou não. Essa suposição pode estar desatualizada. Para alternar a reprodução, trate os dois da mesma forma.
- O BlueCaster continua enviando ao Windows os comandos reproduzir/pausar, próxima, anterior e parar como teclas de mídia. Se a sua ferramenta tratar os botões por conta própria, peça ao usuário que desative **Dispositivos de áudio > Controlar a reprodução pelos botões do dispositivo de áudio**. Os eventos continuam chegando com essa opção desativada.

## Controles rápidos {#quick-controls}

Disponível quando `welcome.features` contém `"tool_controls"`. Cada método altera uma única configuração, então uma ferramenta nunca precisa enviar um perfil inteiro.

{: .warning }
**Experimental até o BlueCaster 3.1.** Os nomes e parâmetros dos métodos ainda podem mudar conforme o feedback recebido. Uma alteração incompatível substitui `"tool_controls"` por um novo nome de recurso, para que a ferramenta saiba qual versão o núcleo aceita.

### Para todos os controles rápidos {#for-every-quick-control}

- `name` é o nome de um perfil salvo. Omita `name` para usar o perfil em transmissão ou, se nada estiver transmitindo, o perfil ativo.
- Um nome desconhecido retorna `profile.not_found`.
- A alteração é salva no perfil e aplicada à transmissão, como uma alteração feita na janela do BlueCaster. Todos os clientes recebem um evento `profiles`.
- Enviar o valor atual não altera nada.

### Microfone {#microphone}

- `profile.set_headset_mic` funciona como os botões de modo do microfone na janela:
  - `off` silencia o microfone, mas mantém o modo atual.
  - `auto` e `on` mudam para esse modo e reativam o som do microfone.
  - Sem o modo de desenvolvedor, `on` retorna `developer.off`.
- `profile.set_mic_muted` silencia ou reativa o microfone do headset sem mudar o modo.
- Os dois métodos de microfone retornam `profile.no_mic_output` enquanto o microfone do headset não estiver configurado para o dispositivo.
- Enquanto o dispositivo está se conectando, os dois métodos de microfone retornam `stream.busy`.

### EQ e volume {#eq-and-volume}

- `profile.set_media_eq` ativa ou desativa o EQ de reprodução sem reconectar a transmissão. Os pontos do EQ são mantidos.
- `stream.volume_step` altera o volume dos fones em `delta` e retorna o novo volume (0-127).
  - O ajuste parte do último volume informado pelos fones.
  - Se nada estiver transmitindo, ou se os fones ainda não informaram um volume, o método retorna `stream.volume_unknown`.
  - Um `delta` fora do intervalo de -127 a 127 retorna `stream.bad_volume_step`.

## Compatibilidade {#compatibility}

- **Recursos.** Verifique `welcome.features` antes de usar um acréscimo. Núcleos anteriores à 2.0.2-beta.10 não enviam esse campo.
- **Solicitações desconhecidas.** Uma solicitação que o núcleo não consegue interpretar (um método desconhecido, parâmetros inválidos) é respondida com o erro `ipc.bad_request`, e a conexão continua aberta.
  - Núcleos anteriores à 2.0.2-beta.10 fecham a conexão nesse caso.
  - Qualquer outro quadro ilegível fecha a conexão.
- **Campos novos.** O núcleo acrescenta campos ao estado e aos eventos com o tempo.
  - Ignore campos desconhecidos; não rejeite uma mensagem por causa deles.
  - Novos tipos de evento são acrescentados da mesma forma: ignore eventos cujo `kind` você não conhece.
- **Mudança de nome na 3.0.0** ([#193](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/193)):
  - O pipe passa a ser `\\.\pipe\bluecaster-<SID>`. Tente primeiro `bluecaster-<SID>` e, se não existir, use `a2dpwb-<SID>`.
  - O núcleo continua escutando também em `\\.\pipe\a2dpwb-<SID>`, com o mesmo protocolo, por pelo menos 6 meses após a 3.0.0. A remoção será anunciada com antecedência nas notas da versão.
  - O mutex do núcleo passa a ser `Local\BlueCaster_Core`. Durante o mesmo período, o núcleo também mantém `Local\A2DPWB_v2_Core`, e as duas remoções serão anunciadas juntas.

## Exemplo {#example}

Um cliente mínimo em Python (somente com a biblioteca padrão) que mostra o estado da transmissão e acompanha as mudanças:

```python
import json, struct, subprocess

sid = subprocess.run(["whoami", "/user", "/fo", "csv", "/nh"],
                     capture_output=True, text=True).stdout.strip().split(",")[1].strip('"')
pipe = open(rf"\\.\pipe\bluecaster-{sid}", "r+b", buffering=0)

def send(msg):
    b = json.dumps(msg).encode()
    pipe.write(struct.pack("<I", len(b)) + b)

def read_exact(n):
    buf = b""
    while len(buf) < n:
        chunk = pipe.read(n - len(buf))
        if not chunk:
            raise EOFError
        buf += chunk
    return buf

def recv():
    (n,) = struct.unpack("<I", read_exact(4))
    return json.loads(read_exact(n))

send({"type": "hello", "protocol": 1, "client": "example/0.1"})
welcome = recv()
assert welcome["type"] == "welcome", welcome
snap = recv()
print("stream:", snap["state"]["stream"]["state"])
while True:
    m = recv()
    if m["type"] == "event" and m["event"]["kind"] == "stream":
        s = m["event"]["value"]
        print("stream:", s["state"], (s.get("info") or {}).get("codec"))
    elif m["type"] == "event" and m["event"]["kind"] == "bye":
        break
```

Para testar uma ferramenta sem mexer no BlueCaster instalado, execute um build de desenvolvimento com as variáveis `BLUECASTER_INSTANCE` e `BLUECASTER_CONFIG_DIR` definidas (consulte [Compilação](building)) e conecte-se ao pipe desse build.
