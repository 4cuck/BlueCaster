---
title: Instalação
layout: default
parent: Início
nav_order: 1
---

# Instalação
{: .no_toc }

## Conteúdo
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Pré-requisitos {#prerequisites}

- **Windows 10 / 11** (x64 ou ARM64)
- **Um adaptador Bluetooth USB para o BlueCaster.** O ideal é um adaptador separado. Um adaptador USB integrado também funciona, mas nesse caso o Windows fica sem Bluetooth próprio (consulte a [Etapa 2](#winusb)).

O próprio BlueCaster atribui o driver WinUSB, então você não precisa do [Zadig](#zadig).

## Instalar o BlueCaster {#installing-bluecaster}

Cada [versão](https://github.com/SeiyaFunaokaJP/BlueCaster/releases) é publicada em dois formatos, com os mesmos arquivos.

| | Instalador | Portátil |
|:--|:--|:--|
| Arquivo (x64) | `BlueCaster-<version>-win64-setup.exe` | `BlueCaster-<version>-win64-portable.zip` |
| Arquivo (ARM64) | `BlueCaster-<version>-arm64-setup.exe` | `BlueCaster-<version>-arm64-portable.zip` |
| Como iniciar | Atalho **BlueCaster** no menu Iniciar | Extraia em qualquer pasta e execute `bluecaster.exe` |
| Atualizações | **Configurações > Atualizações > Atualizar agora** | O aplicativo apenas avisa |
| Local do programa | `%LOCALAPPDATA%\BlueCaster\` | A pasta onde você extraiu |

- O instalador não exige permissão de administrador e inclui um desinstalador.
- A versão portátil precisa de `bluecaster.exe`, `bluecaster-core.exe` e `bluecaster-driver.exe` na mesma pasta.
- Os dois formatos guardam configurações, perfis, chaves de link e firmware em `%APPDATA%\BlueCaster`, então você pode alternar entre eles.

{: .warning }
A desinstalação exclui `%APPDATA%\BlueCaster`, a menos que você desmarque **Excluir dados do usuário**.

Está atualizando da v1 ou da 2.0.x (A2DP Windows Bridge)? Execute o instalador sobre a versão antiga. Suas configurações e pareamentos são mantidos ([detalhes](upgrading#from-v1)).

## Etapa 1: Configuração inicial {#first-run}

Conecte o adaptador Bluetooth USB e inicie o BlueCaster. O **Assistente de configuração** leva você até a primeira conexão em quatro passos.

- O assistente abre quando ainda não há nenhum dispositivo de áudio ou nenhum adaptador com WinUSB.
- **Configurar depois** pula o restante. **Configurações > Avançado > Executar configuração** abre o assistente novamente.

### 1. Escolher o adaptador {#1-choose-the-adapter}

- Se o seu adaptador não aparecer, conecte-o e clique em **Atualizar**.
- Adaptadores marcados como **Incompatível** não podem ser selecionados.

### 2. Driver e firmware {#2-driver-and-firmware}

**Configurar este adaptador** substitui o driver do adaptador pelo WinUSB ([Etapa 2](#winusb)) e baixa o firmware Realtek necessário ([Firmware](#firmware)). O Windows pede permissão de administrador.

{: .warning }
Dispositivos que o Windows pareou por meio deste adaptador, como um teclado ou mouse, param de funcionar no Windows enquanto o BlueCaster usa o adaptador. **Configurar este adaptador** mostra esses dispositivos antes, e **Cancelar** mantém todos funcionando. Dispositivos com receptor USB próprio não são afetados.

### 3. Encontrar seus dispositivos de áudio {#3-find-your-audio-devices}

1. Coloque o dispositivo de áudio no modo de pareamento. A busca começa automaticamente.
2. Clique em **Conectar** ao lado do dispositivo, ou digite o endereço dele e clique em **Usar**.
3. O BlueCaster salva o dispositivo com o codec em Automático (o melhor que o dispositivo suporta) e se conecta a ele.

- **Adicionar um dispositivo** desconecta o dispositivo atual e procura outro.
- **Importar pareamentos do Windows** traz os dispositivos que o Windows pareou por meio deste adaptador ([Etapa 3](#headphones)).
- **Avançar** também funciona sem dispositivo. Você pode adicionar dispositivos depois em **Dispositivos de áudio**.

#### Cabos virtuais {#virtual-cables}

Dispositivos novos usam o **Hi-Fi Cable** como origem se ele estiver instalado. Caso contrário, usam o VB-CABLE.

| Cabo | Recomendado para | No assistente |
|:--|:--|:--|
| Hi-Fi Cable | Som (adiciona o menor atraso) | **Baixar** abre a página da VB-Audio |
| VB-CABLE | O microfone dos fones de ouvido | **Instalar** baixa e instala o pacote da VB-Audio (1,3 MB) |

- Se a solicitação de administrador do VB-CABLE não aparecer, reinicie o Windows.
- Quando o BlueCaster encontra um cabo novo, os dispositivos configurados com **Dispositivo padrão** passam a usar esse cabo.

{: .note }
Os dois cabos são donationware da VB-Audio ([vb-cable.com](https://vb-cable.com/)). O BlueCaster não inclui o VB-CABLE, e as doações vão para a VB-Audio. Empresas e outras organizações precisam de uma licença por instalação ([licenciamento](https://vb-audio.com/Services/licensing.htm)).

### 4. Configurações gerais {#4-general-settings}

Escolha o tema e as opções de inicialização, notificações e atualizações, como em Configurações. A configuração inicial ativa **Iniciar com o Windows** e **Iniciar na área de notificação**.

## Etapa 2: Atribuir o WinUSB ao adaptador {#winusb}

O BlueCaster controla o adaptador diretamente pelo WinUSB, o driver USB genérico incluído no Windows. Com um **adaptador dedicado**, o Bluetooth integrado continua funcionando no Windows.

O botão **Configurar este adaptador** do assistente faz isso por você. Para fazer manualmente:

1. Abra a tela **Adaptadores**.
2. Clique em **Substituir pelo driver WinUSB** e confirme a solicitação de administrador.
3. A linha do driver passa a mostrar **WinUSB**.

Se a linha do driver mostrar **Reconecte ou reinicie o Windows**, desconecte o adaptador e conecte-o novamente (se for um adaptador integrado, reinicie o Windows). Até lá, a conexão falha com `failed to initialize WinUSB (error 50)`.

{: .warning }
Enquanto o adaptador estiver com o WinUSB, o Bluetooth do próprio Windows não pode usá-lo. Se você entregar um adaptador integrado ao BlueCaster, **o PC fica totalmente sem Bluetooth do Windows** (sem mouses, teclados ou outros dispositivos de áudio) até você restaurar o driver original.

### Devolver o adaptador ao Windows {#giving-the-adapter-back-to-windows}

**Restaurar driver original**, na tela **Adaptadores**, devolve o adaptador ao Bluetooth do Windows.

- O Windows usa apenas um adaptador Bluetooth por vez. Se outro adaptador estiver ativo, desabilite-o no Gerenciador de Dispositivos e reconecte este.
- Fones de ouvido que o Windows tinha pareado por meio deste adaptador se conectam no Windows sem precisar parear novamente. O BlueCaster repassa a nova chave ao Windows.
- Dispositivos LE (LE Audio) precisam ser pareados novamente no Windows. O modo de desenvolvedor pode tentar repassar também as chaves LE ([Avançado](advanced#developer-debug)).

### Ao desinstalar {#when-you-uninstall}

| Opção | O que faz | Padrão |
|:--|:--|:--|
| **Restaurar o driver Bluetooth original** | Restaura todos os adaptadores aos quais o BlueCaster atribuiu o WinUSB | Marcada |
| **Excluir dados do usuário** | Exclui configurações, codecs, pareamentos e firmware em `%APPDATA%\BlueCaster` | Marcada |
| **Remover o VB-CABLE** | Aparece quando o VB-CABLE está instalado | Desmarcada, porque outros aplicativos podem usá-lo |
| **Remover o Hi-Fi Cable** | Aparece quando o Hi-Fi Cable está instalado | Desmarcada, porque outros aplicativos podem usá-lo |

- Para adaptadores configurados com o Zadig, **Restaurar o driver Bluetooth original** vem desmarcada por padrão. Se você marcar essa opção, o Windows escolhe um driver para eles.
- Atualizações e a desinstalação silenciosa (`/S`) mantêm o WinUSB e os seus dados de usuário.

### Usar o Zadig {#zadig}

Um driver WinUSB instalado pelo [Zadig](https://zadig.akeo.ie/) funciona igualmente bem:

1. No Zadig, escolha **Options > List All Devices**.
2. Selecione o seu adaptador Bluetooth USB.
3. Selecione **WinUSB** e clique em **Replace Driver**.

### Manualmente no Gerenciador de Dispositivos {#device-manager}

Use o Gerenciador de Dispositivos (clique com o botão direito em **Iniciar**) se o adaptador não aparecer na lista do BlueCaster ou se um botão da tela **Adaptadores** falhar. As duas tarefas exigem permissão de administrador.

**Substituir pelo driver WinUSB**

1. Encontre o adaptador em **Bluetooth**. **Exibir > Dispositivos por conexão** ajuda a diferenciá-lo do Bluetooth integrado.
2. Clique com o botão direito no adaptador > **Atualizar driver** > **Procurar drivers no meu computador** > **Permitir que eu escolha em uma lista de drivers disponíveis em meu computador**.
3. Se o Windows pedir um tipo de dispositivo, escolha **Dispositivos USB (barramento serial universal)**.
4. Desmarque **Mostrar hardware compatível**, escolha **Dispositivo WinUsb** como fabricante e como modelo, clique em **Avançar** e confirme.
5. Reinicie o BlueCaster ou abra a tela **Adaptadores** novamente.

**Restaurar o driver original**

1. Em **Dispositivos USB (barramento serial universal)**, clique com o botão direito no adaptador > **Desinstalar dispositivo**. Se o driver veio do Zadig, marque também **Tentar remover o driver deste dispositivo**.
2. Desconecte o adaptador e conecte-o novamente. O Windows instala o driver padrão.
3. Se o adaptador passar a mostrar um ponto de exclamação amarelo (por exemplo, Código 31), escolha **Atualizar driver** > **Procurar drivers no meu computador** > **Permitir que eu escolha em uma lista de drivers disponíveis em meu computador** > **Adaptador Bluetooth Genérico**.

## Etapa 3: Encontrar seus fones de ouvido {#headphones}

Coloque os fones no modo de pareamento e clique em **Buscar dispositivos** em **Dispositivos de áudio**. A busca dura 30 segundos. No assistente, a busca continua até que um dispositivo se conecte.

### Digitar o endereço manualmente {#entering-the-address-by-hand}

Se a busca não encontrar os fones, digite o endereço Bluetooth deles em **Manual:** e clique em **Usar**. Qualquer formato comum funciona, como `AA:BB:CC:DD:EE:FF` ou `AABBCCDDEEFF`.

Para ver o endereço de fones pareados com o Windows, abra **Configurações > Bluetooth e dispositivos**, clique no dispositivo e depois em **Propriedades**.

### Importar pareamentos do Windows {#importing-pairings-from-windows}

Fones que o Windows pareou por meio deste adaptador podem manter esse pareamento.

- **Importar pareamentos do Windows**, no assistente, mostra esses fones. Dispositivos importados se conectam sem entrar no modo de pareamento.
- O Windows pede permissão de administrador.
- **Adicionar mesmo assim** pareia um desses dispositivos novamente, como um dispositivo novo.

Fones novos começam com o codec em **Automático** e o áudio do sistema como origem. Consulte [Uso](usage) para todo o resto.

---

## Firmware (adaptadores Realtek) {#firmware}

Adaptadores com chip Realtek (como o TP-Link UB500) precisam do firmware da Realtek. Adaptadores CSR não precisam de nenhum. Para outros chips, consulte [Adaptadores recomendados](#adapters).

{: .note }
Sem o firmware, um adaptador Realtek ainda é reconhecido e parece normal, mas a conexão ou a transmissão falha. O adaptador mantém o firmware carregado até ficar sem energia. Por isso, remover os arquivos só tem efeito depois de reiniciar o PC ou reconectar o adaptador.

### No aplicativo (download guiado) {#in-the-app-guided-download}

A tela **Adaptadores** e o assistente mostram o status do firmware:

| Status | Significado |
|:--|:--|
| **Firmware OK** | Os arquivos de firmware estão no lugar |
| **Não requer arquivos Realtek** | O chip está configurado como **Não Realtek** |
| **Firmware não encontrado** | Faltam arquivos. O status mostra quais são |

**Baixar firmware** baixa os arquivos do linux-firmware (kernel.org), verifica e salva os arquivos na pasta de firmware. Os arquivos não fazem parte do BlueCaster e só são baixados quando você pede.

### Download manual {#manual-download}

1. **Abrir página de download** abre [linux-firmware/rtl_bt](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/rtl_bt). Baixe os arquivos `.bin` de firmware e de configuração do seu chip (como `rtl8761bu_fw.bin` e `rtl8761bu_config.bin`).
2. **Abrir pasta de firmware** abre `%APPDATA%\BlueCaster\firmware`. Coloque os dois arquivos ali.

{: .note }
Esses arquivos proprietários da Realtek vêm do projeto linux-firmware. Consulte [WHENCE](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/WHENCE) para ver os termos de redistribuição.

### RTL8761B com o driver da Realtek para Windows {#rtl8761b-with-realteks-windows-driver}

Se o driver da Realtek para Windows estiver instalado, um adaptador RTL8761B (como o TP-Link UB500) não precisa de nenhum download. O BlueCaster usa o firmware do driver.

Para carregar os arquivos da pasta de firmware em vez disso, selecione **Usar firmware personalizado** no quadro de firmware do adaptador. **Usar firmware do driver** volta a usar o firmware do driver.

### Outros fabricantes {#other-vendors}

Para outros fabricantes, uma etiqueta mostra de onde vem o firmware:

| Etiqueta | Fabricante | Observações |
|:--|:--|:--|
| **Do driver da MediaTek** | MediaTek | Mantenha o driver do fabricante para Windows instalado |
| **Do driver da Qualcomm** | Qualcomm | Mantenha o driver do fabricante para Windows instalado |
| **Do driver Wi-Fi** | Marvell | Mantenha o Wi-Fi ligado |
| **Da pasta de firmware** | Intel | Consulte [Detalhes da Intel](#intel-details) |
| **Opcional** | Broadcom | Consulte [Detalhes da Broadcom](#broadcom-details) |
| **Desnecessário** | CSR, Barrot, Actions, Realtek RTL8761C | |

Depois do carregamento, a etiqueta mostra **Carregado** ou **Não carregado**.

### Configuração do chip Bluetooth {#bluetooth-chip-setting}

A lista **Chip Bluetooth** da tela **Adaptadores** define se o BlueCaster envia firmware Realtek ao adaptador:

| Opção | Significado |
|:-------|:--------|
| **Automático** (padrão) | Escolhe o chip dos adaptadores Realtek conhecidos. Os outros adaptadores não recebem firmware Realtek |
| **Não Realtek** | Nunca envia firmware Realtek |
| **RTL8761BU**, **RTL8822CU**, ... | Para um adaptador Realtek que o Automático não reconhece, como um produto OEM |
| **Custom** | Envia `custom_fw.bin` e `custom_config.bin` da pasta de firmware no lugar dos arquivos do chip. Só para adaptadores Realtek que o Automático reconhece |

{: .warning }
Não escolha um chip Realtek nem **Custom** para um adaptador que não seja Realtek. O adaptador pode não iniciar.

---

## Adaptadores recomendados {#adapters}

Adaptadores USB Bluetooth 5.0+ funcionam melhor com taxas de bits altas, como as do LDAC. [Hardware verificado](hardware) lista os adaptadores e fones que os usuários já testaram.

| Chipset | Produtos de exemplo | Firmware | Observações |
|:--------|:-----------------|:---------|:------|
| Realtek | TP-Link UB500, RTL8761BU | Do driver da Realtek, ou [baixe-o](#firmware) | O mais testado |
| Realtek | RTL8852BD (`0BDA:B853`), RTL8852BT, RTL8922A | Do driver da Realtek para Windows, ou o arquivo indicado no registro | Ainda não testado em hardware real |
| Realtek | Adaptadores RTL8761C (ASUS USB-BT540, USB-BT600, Edimax `7392:F611`) | Não é necessário | Funcionam sem configuração extra |
| Realtek | RTL8922D | – | Incompatível ([ajude a adicionar suporte](chip-support)) |
| CSR | Adaptadores CSR8510 | Não é necessário | Funcionam sem configuração extra |
| Barrot | Adaptadores Bluetooth 5.3 / 5.4 / 6.0 (`33FA:0001`, `33FA:0010`, `33FA:0012`) | Não é necessário | Dois relatos de usuários até agora |
| Barrot | Adaptadores Bluetooth 6.0 (`33FA:0013`, `33FA:0014`) | Não é necessário | Ainda não testado em hardware real |
| Marvell | Microsoft Surface Pro / Surface Book (88W8897) | Do driver Wi-Fi: mantenha o Wi-Fi ligado | Ainda não testado em hardware real |
| Actions | Adaptadores ATS2851 (`10D7:B012`) | Não é necessário | Ainda não testado em hardware real |
| Broadcom | ASUS BT400 (BCM20702), outros BCM20702 / BCM20703 / BCM43142 | Patch opcional ([detalhes](#broadcom-details)) | Funciona sem o patch |
| Intel | 7260 / 3160 / 7265 / 3165 / 3168 / 8260 / 8265 / 9260 / AX200 / AX201 / AX210 / AX211 | `ibt-*.sfi` + `ibt-*.ddc` ([detalhes](#intel-details)) | A leitura dos arquivos do driver da Intel ainda não foi testada em hardware real |
| MediaTek | MT7925, MT7927, MT7922, MT7921, MT7902 (AMD RZ717, RZ738, RZ616, RZ608) | `BT_RAM_CODE_MT*_hdr.bin` do driver da MediaTek, ou `mediatek/` do linux-firmware | O MT7927 ainda não foi testado em hardware real |
| MediaTek | MT7663 | Arquivo de patch do driver da MediaTek, ou o arquivo indicado no registro | Ainda não testado em hardware real |
| Qualcomm | QCA61x4, QCA9377, WCN6855 (FastConnect 6900), WCN785x (FastConnect 7800) | Do driver da Qualcomm, ou `qca/` do linux-firmware | Ainda não testado em hardware real |
| Qualcomm Atheros | AR3012 e outros AR30xx (notebooks mais antigos) | Do driver da Qualcomm Atheros, ou os arquivos indicados no registro | Ainda não testado em hardware real |
| MediaTek, Qualcomm | MT7935, MT7630, MT7650, QCA6290 | – | Incompatíveis ([ajude a adicionar suporte](chip-support)) |

Coloque na pasta de firmware os arquivos do linux-firmware ou os arquivos indicados no registro.

### Escolher entre vários adaptadores {#choosing-between-several-adapters}

O BlueCaster usa o primeiro adaptador com WinUSB que encontra. Para usar outro, clique em **Usar este adaptador** no cartão desse adaptador, na tela **Adaptadores**.

### Detalhes da Broadcom {#broadcom-details}

- O BlueCaster envia ao adaptador o patch do driver da Broadcom para Windows, se esse driver estiver instalado. Um arquivo PatchRAM `.hcd` na pasta de firmware tem prioridade.
- Se o patch falhar, o BlueCaster pede que você reconecte o adaptador e depois ignora o patch.
- O patch do driver ainda não foi testado em hardware real.

### Detalhes da Intel {#intel-details}

- Depois de uma inicialização a frio, o adaptador precisa dos arquivos `ibt-*.sfi` e `ibt-*.ddc` indicados no registro.
- O BlueCaster lê esses arquivos do driver da Intel para Windows, se esse driver estiver instalado. Caso contrário, coloque na pasta de firmware os arquivos de `intel/` do linux-firmware.
- Os modelos 7260 / 3160 / 7265 / 3165 / 3168 não precisam de arquivos.
