---
title: Options avancées et mode développeur
layout: default
parent: Accueil
nav_order: 2.3
---

# Options avancées et mode développeur
{: .no_toc }

Des outils pour tester des appareils, régler la liaison et vérifier ce que BlueCaster envoie. La plupart des utilisateurs n'en ont jamais besoin.

- La plupart de ces outils nécessitent **Paramètres > Avancé > Mode développeur**.
- Les autres sont des outils pour experts : la ligne de commande, les captures HCI et le test avec récepteur pair.

## Table des matières
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Mode développeur {#developer-mode}

**Paramètres > Avancé > Mode développeur** s'applique sans redémarrage. Le mode développeur ajoute :

- les écrans [Développeur](#developer) et **Outils**
- la **Structure des trames** SBC dans les réglages du codec (voir [Options des codecs](#developer-codec-options))
- plus de détails dans le journal

Les éléments suivants ont aussi chacun leur propre interrupteur :

- le codec **Opus (PipeWire)** : **Codec Opus (PipeWire)** dans **Développeur > Flux > Réglages des codecs**
- l'étiquette **Services** dans **Périphériques audio** et ses clés d'association : **Afficher les services** et **Afficher les clés d'association** dans **Développeur > Débogage** (voir [Services et clés d'association](#shared-pairing))
- **Lire les infos de la puce** dans **Adaptateur** : **Outils de la puce et adaptateurs non pris en charge** dans **Outils > Choisir les outils** (voir [Puce](#developer-chip))

## Développeur {#developer}

L'écran **Développeur** sert à tester des appareils et à résoudre des problèmes. Certains de ses réglages ne fonctionnent qu'avec certains appareils. L'écran a cinq onglets : **Fonctionnalités**, **Flux**, **Adaptateur**, **Journalisation** et **Débogage**.

En mode développeur, le menu affiche aussi l'écran **Outils**. Choisissez les outils qu'il propose dans **Outils > Choisir les outils**.

### Fonctionnalités {#developer-app-settings}

L'onglet **Fonctionnalités** regroupe ses interrupteurs sous **Audio**, **Affichage** et **Mises à jour**. Une fonctionnalité désactivée est masquée et n'est pas utilisée.

| Réglage | Rôle | Par défaut |
|:--------|:-----|:-----------|
| **Utiliser le mélangeur de volume** | Active l'écran **Mélangeur de volume**, la liste des applications du volet et la coupure de la sortie (voir [Mélangeur de volume et coupure de la sortie](#volume-mixer)). Déconseillé : VB-CABLE est un meilleur moyen de garder le PC silencieux | Désactivé |
| **Afficher tous les appareils audio dans les listes de sources** | **Source de sortie** et **Source d'entrée** dans **Périphériques audio** proposent tous les périphériques, y compris ceux qui ne conviennent pas (voir [Tous les appareils audio dans les listes de sources](#every-audio-device)) | Désactivé |
| **Masquer l'avertissement sur les périphériques audio virtuels** | Retire l'avertissement signalant qu'un câble de VB-Audio manque (voir [Câbles virtuels](usage#virtual-cables)) | Désactivé |
| **Inclure les versions alpha dans les mises à jour** | Propose aussi les versions alpha : des builds publiées entre deux bêtas, par exemple avec la prise en charge d'une nouvelle puce, plus fréquentes et moins testées | Activé dans les versions alpha |

L'onglet propose aussi **Crossfeed** (voir [Crossfeed](#crossfeed)) et **Afficher le niveau de batterie sur l'icône de la zone de notification** (voir [Zone de notification et volet](usage#tray)).

### Réglages des codecs {#developer-codec-settings}

Dans l'onglet **Flux**, sous **Réglages des codecs** :

- **Codec Opus (PipeWire)** : ajoute la carte **Opus (PipeWire)** dans **Codecs** (voir [Opus (PipeWire)](#opus-pipewire)).
- Des interrupteurs pour comprendre pourquoi un appareil reste muet : bit marqueur RTP, configuration AAC et options de l'encodeur.
- La **Taille max. des paquets média** de chaque appareil enregistré (voir [Taille max. des paquets média](#max-packet)).
- **Utiliser les réglages de chaque codec quand il est choisi automatiquement** : avec la sélection automatique activée, le **…** d'une carte de codec s'ouvre sans désactiver la sélection automatique. Le codec choisi automatiquement se connecte alors avec ces réglages au lieu de ceux d'Auto.
- **Adapter la fréquence et la profondeur de bits à la sortie du PC** : une fréquence d'échantillonnage ou une profondeur de bits réglée sur Auto suit le format du périphérique de sortie dans les paramètres de son de Windows, au lieu de 48 kHz.
  - Parmi les fréquences que l'appareil annonce pour le codec, BlueCaster prend celle du PC, sinon la plus proche de la même famille (multiples de 44,1 ou de 48 kHz), sinon la plus proche au-dessus.
  - Une sortie 16 bits diffuse en 16 bits.
- **Ignorer le débit maximal de l'appareil** : chaque codec fonctionne au débit de la qualité choisie, même si l'appareil annonce un maximum plus bas (le débit de LHDC V5, d'AAC ou d'Opus 05, ou le bitpool SBC).
  - L'écran **Codecs** propose alors toutes les qualités et tous les bitpools.
  - Au-delà de son maximum, un appareil peut décrocher ou devenir muet.
- **ABR plus rapide, avec des débits plus élevés** : avec l'ABR activé, LHDC V5 monte au-delà de 400 kbps, jusqu'à 1000 kbps ou jusqu'au maximum de l'appareil.
  - Au-delà de 400 kbps, LHDC V5 redescend d'un niveau à la fois quand la connexion faiblit.
  - LDAC augmente la qualité d'un niveau par seconde, au lieu de toutes les 2 à 6 secondes.
  - Sur une connexion faible, attendez-vous à plus de coupures.
- **Limite de la file d'envoi** (voir [Limite de la file d'envoi](#send-queue-limit)).
- **Encoder à l'envoi** : quand la liaison est bloquée, l'audio attend non encodé, et non sous forme de paquets déjà encodés.
  - Avec l'ABR activé (SBC, SBC XQ, LDAC, LHDC V5 et aptX Adaptive), l'audio part alors au débit auquel l'ABR est descendu entre-temps, et non à celui du début du blocage.
  - Le blocage lui-même n'est pas raccourci : rien ne part avant que la radio reprenne. Seul le rattrapage qui suit demande moins de données.
  - L'audio qui attend plus longtemps que la limite de la file d'envoi est abandonné dans les deux cas. Diagnostic compte l'audio en attente dans l'attente de la file d'envoi.

Dans **Codecs**, les réglages d'AAC, LHDC V5, Opus et Opus (PipeWire) comportent **Débit de l'encodeur (kbit/s)** dans l'onglet **Développeur** :

- L'encodeur utilise ce débit au lieu de celui de la qualité choisie. Laissez le champ vide pour revenir au débit de la qualité.
- LHDC V5 accepte n'importe quel débit de 64 à 1000 kbit/s, pas seulement les paliers qu'utilise Android. Un débit entre deux paliers peut faire tenir deux trames par paquet au lieu d'une : le casque reçoit alors deux fois moins de paquets.
- Les limites de l'appareil et la taille des paquets média s'appliquent toujours. Le journal indique le débit utilisé. Pour LHDC V5, il indique aussi le nombre de trames par paquet.
- Définir un débit désactive l'ABR de LHDC V5.
- Certains casques deviennent muets à des débits qu'Android n'utilise jamais.

Tous ces réglages sont désactivés par défaut et s'appliquent au démarrage du flux suivant. Tant que l'un d'eux est activé, un bandeau le signale. **Tout désactiver** les réinitialise.

### Fabricants {#developer-vendors}

Dans l'onglet **Flux**, **Fabricants** définit si BlueCaster utilise les protocoles propres aux écouteurs : Huawei pour LDAC et la faible latence, OPPO pour le Hi-Res, vivo pour LE Audio, AirPods et de nombreux autres écouteurs pour la batterie, le contrôle du bruit, l'égaliseur et le multipoint (voir [Codecs](usage#codecs)).

- Chaque fabricant a un **Protocole du fabricant** :
  - **Automatique** (par défaut) : les écouteurs qui s'identifient comme des appareils de ce fabricant, quel que soit leur nom
  - **Toujours** : n'importe quel appareil
  - **Jamais**
- OPPO propose aussi **Demander Hi-Res à chaque connexion (reconnexion à chaque fois)**.
- vivo propose aussi **Vérifier LE Audio à chaque connexion**.
- Sony : quand vous choisissez LDAC, BlueCaster active le mode qualité sonore du casque. Ce réglage n'a pas encore été essayé avec un vrai casque, il ne fonctionne donc qu'en mode développeur.
- Nothing (et CMF) : quand vous choisissez LDAC ou LHDC V5, BlueCaster règle l'option codec haute résolution des écouteurs sur ce codec. Ce réglage n'a pas encore été essayé avec de vrais écouteurs, il ne fonctionne donc qu'en mode développeur.
- Soundcore : quand vous choisissez LDAC, BlueCaster active le réglage LDAC des écouteurs. Cette fonction n'a pas encore été testée avec de vrais écouteurs, elle ne fonctionne donc qu'en mode développeur.
- EarFun : quand vous choisissez LDAC ou un codec aptX, BlueCaster règle le codec des écouteurs en conséquence. Pour les écouteurs qui ne s'identifient pas comme des appareils EarFun, choisissez **Toujours**. Ce réglage n'a pas encore été essayé avec de vrais écouteurs, il ne fonctionne donc qu'en mode développeur.
- Technics, Edifier, Audio-Technica, UGREEN et Cambridge Audio : quand vous choisissez LDAC, BlueCaster active le réglage LDAC du casque. Chez Audio-Technica, seuls certains modèles sont pris en charge. Ce réglage n'a pas encore été essayé avec un vrai casque, il ne fonctionne donc qu'en mode développeur.
- Récepteurs FiiO (série BTR) : quand vous choisissez LDAC, aptX, aptX HD ou AAC et que le récepteur ne le propose pas, BlueCaster active ce codec dans le récepteur. FiiO Control désactive tous les codecs qui n'y sont pas cochés. BlueCaster ne désactive jamais de codec. Si le codec n'apparaît toujours pas, BlueCaster rétablit la liste de codecs précédente. Seuls les modèles connus de BlueCaster sont modifiés. Ce réglage n'a pas encore été essayé avec de vrais récepteurs, il ne fonctionne donc qu'en mode développeur.
- SoundPEATS, QCY et Moondrop : quand vous choisissez LDAC, BlueCaster active le réglage LDAC des écouteurs. BlueCaster ne peut pas reconnaître ces écouteurs par leur fabricant, donc **Automatique** ne s'applique jamais. Choisissez plutôt **Toujours** pour ce fabricant. BlueCaster ne modifie alors que les écouteurs qui répondent comme ceux de ce fabricant, et ne touche pas aux autres appareils. Les écouteurs SoundPEATS ne sont pas modifiés tant que le multipoint est activé. Pour QCY, LE Audio ou les appareils auditifs doivent être activés, car BlueCaster trouve les écouteurs QCY en Bluetooth LE. Ce réglage n'a pas encore été essayé avec de vrais écouteurs, il ne fonctionne donc qu'en mode développeur.
- SoundPEATS, EarFun, UGREEN, 1MORE et Moondrop : avec **Automatique**, BlueCaster peut reconnaître ces écouteurs à leur façon de répondre pour le contrôle du bruit. Si le contrôle du bruit n'apparaît pas, choisissez **Toujours** pour le fabricant, puis reconnectez les écouteurs.
- Technics : pour le contrôle du bruit, le niveau de batterie et l'égaliseur, choisissez **Toujours**. Les écouteurs Technics indiquent le fabricant de leur puce au lieu de Technics, donc **Automatique** ne les reconnaît pas. BlueCaster ne pilote que les modèles EAH-AZ80 et EAH-AZ100.
- Si vous choisissez **Toujours** pour plusieurs fabricants, BlueCaster les essaie l'un après l'autre pour le contrôle du bruit, en commençant par le fabricant indiqué par les écouteurs.
- Les modifications s'appliquent au démarrage du flux suivant. Tant que l'un de ces réglages est modifié, un bandeau le signale, et **Tout désactiver** les réinitialise.
- Ces réglages ne sont pas utilisés tant que le mode développeur est désactivé.

### Adaptateur {#developer-adapters}

- **Mode combiné pour éviter les canaux Wi-Fi** (voir [Combiné](#afh-blend)).
- **Utiliser le firmware du pilote de l'adaptateur pour les puces Realtek autres que RTL8761B**.
- **Afficher les appareils qui ne sont pas des adaptateurs Bluetooth** : pour un adaptateur absent de la liste **Adaptateur**.
- **MediaTek LE Audio** : des expériences pour les adaptateurs MediaTek.

### Journalisation {#developer-logging}

- La durée de conservation des fichiers journaux (7 jours par défaut).
- La limite de taille quotidienne (100 Mo par défaut).
- Une journalisation détaillée permanente : sans limite de 24 heures ou d'1 heure, et active dès le démarrage du cœur.
- La ligne d'état du flux, toutes les 10 secondes.
- **Journaliser les premiers paquets** : écrit dans le journal la taille, l'horodatage et les premiers octets de chaque paquet.
- **Ajouter un marqueur** : écrit une ligne numérotée dans le journal, pour retrouver ce moment plus tard.

Désactiver le mode développeur rétablit les valeurs par défaut.

### Test avec récepteur pair {#developer-receiver}

Pour utiliser cet outil, activez **Test avec récepteur pair** dans **Outils > Choisir les outils**. L'outil diffuse vers le récepteur de mesure sur un autre PC et compare ce qui a été envoyé avec ce qui est arrivé (voir [Test avec récepteur pair](#receiver)).

### Puce {#developer-chip}

- Pour utiliser cet outil, activez **Outils de la puce et adaptateurs non pris en charge** dans **Outils > Choisir les outils**.
- Exécute un script de puce sur un adaptateur sous WinUSB : des requêtes à la puce, saisies ou chargées depuis un fichier.
- L'outil s'adresse à ceux qui ajoutent la prise en charge d'une puce (voir [Ajouter la prise en charge d'une puce](chip-support#chip-scripts)).
- Les lignes susceptibles de modifier la puce ne s'exécutent qu'après un clic sur **Les exécuter**.
- Le Bluetooth s'arrête pour cela et redémarre à la prochaine utilisation.

Avec le même interrupteur activé, **Adaptateur** propose aussi :

- **Lire les infos de la puce**, sur un adaptateur sous WinUSB : enregistre dans `logs\probe\` les réponses de la puce à quelques commandes de lecture, pour ceux qui voudraient en ajouter la prise en charge. Le Bluetooth s'arrête pour cela et redémarre à la prochaine utilisation. **Signaler sur GitHub** ouvre ensuite une issue préremplie avec ces informations.
- WinUSB pour un adaptateur que BlueCaster ne peut pas utiliser (voir [Adaptateurs que BlueCaster ne peut pas utiliser](usage#unsupported-adapters)).

### Débogage {#developer-debug}

Des expériences, toutes désactivées par défaut.

- **Afficher les services** (voir [Services et clés d'association](#shared-pairing)).

Sous **Clés d'association et Windows** :

- **Afficher les clés d'association** (voir [Clés d'association](#pairing-keys)).
- **Copier aussi les clés LE dans Windows lors de la restauration du pilote d'origine** : lors de **Restaurer le pilote d'origine**, écrit les clés LE de BlueCaster (Long Term Key, EDIV, Rand, taille de clé, Identity Resolving Key) dans Windows.
  - Cela ne concerne que les appareils dont Windows garde déjà des clés LE pour cet adaptateur.
  - Les anciennes clés de Windows sont sauvegardées dans `pairing\replaced_windows_keys.json`, lisible uniquement par votre utilisateur Windows.
- **Comparer avec Windows** (autorisation de l'administrateur) : compte, pour un adaptateur, les appareils dont les clés de liaison et les clés LE sont identiques dans BlueCaster et dans Windows, différentes, ou présentes d'un seul côté.
  - Le résultat n'affiche et ne journalise que des nombres, jamais une adresse ni une clé : il peut donc être partagé sans risque.
  - Le résultat liste aussi les noms, types et tailles des valeurs que Windows garde pour l'adaptateur et ses appareils LE, jamais leur contenu.

## Options des codecs {#developer-codec-options}

### Structure des trames SBC {#sbc-frame-setup}

**Structure des trames**, dans les réglages de SBC et de SBC XQ, nécessite le mode développeur.

- Règle les blocs, les sous-bandes, l'allocation des bits et, pour SBC, le mode de canal.
- Auto garde 16 blocs, 8 sous-bandes, Loudness et Joint stereo.
- Si l'appareil n'accepte pas une valeur, BlueCaster utilise Auto pour celle-ci à la connexion.
- Sur un appareil Sony testé par un utilisateur, 12 blocs déforment le son et peuvent provoquer une déconnexion. La sortie de l'encodeur se décode pourtant correctement, et les autres nombres de blocs fonctionnent bien.
- Vos choix restent enregistrés, mais ne sont pas utilisés tant que le mode développeur est désactivé.

### aptX Adaptive: Horodatée par la source {#aptx-adaptive-source-timed}

L’option **Horodatée par la source** se trouve dans les réglages d’aptX Adaptive et d’aptX Adaptive LL. Elle ne nécessite pas le mode développeur.

- Elle sert aux casques qui restent muets en aptX Adaptive, comme le Bose QC Ultra Headphones.
- BlueCaster indique dans chaque paquet le moment où le jouer, d’après l’horloge de l’adaptateur Bluetooth.
- L’adaptateur doit pouvoir communiquer cette horloge. Sinon, la diffusion ne démarre pas et le journal en indique la raison.

### Opus (PipeWire) {#opus-pipewire}

- La carte **Opus (PipeWire)** correspond au codec Opus 05 de PipeWire, destiné aux récepteurs PipeWire. La carte ne s'affiche que si **Développeur > Flux > Réglages des codecs > Codec Opus (PipeWire)** est activé.
- BlueCaster n'utilise Opus 05 que si vous le choisissez, quelle que soit la place de sa carte. Si cet interrupteur est désactivé, Opus 05 n'est pas utilisé, même s'il est choisi.

#### Détails sur Opus 05 {#opus-05}

Opus 05 est le codec propriétaire Opus A2DP propre à PipeWire (identifiant fabricant 0x000005F1, codec 0x1005 ; `opus_05` de PipeWire). Seul PipeWire l'implémente : le récepteur doit donc être un PC qui exécute PipeWire en tant que récepteur A2DP.

- BlueCaster n'envoie que de la musique en stéréo (pas de 5.1 / 7.1, pas de voie de retour).
- 48 kHz, trames de 10 ms (20 ms si le récepteur ne prend en charge que celles-ci).
- Même encodeur libopus et mêmes débits qu'Opus, plafonnés à la limite du récepteur.
- Auto ne le choisit jamais. Choisissez-le dans **Codecs** (interrupteur activé) ou avec `-c opus05`.
- Opus 05 réussit le test de bout en bout avec un récepteur virtuel qui présente les capacités de PipeWire, mais n'a pas été essayé avec un vrai récepteur PipeWire.

| Ubuntu | PipeWire | Décode |
|:--|:--|:--|
| 24.04 LTS | 1.0.5 | Opus 05 seulement |
| 25.10 | 1.4.7 | Opus 05 et l'Opus d'Android |
| 26.04 LTS | 1.6.2 | Opus 05 et l'Opus d'Android |

En tant que récepteur A2DP, PipeWire décode Opus 05 depuis la 0.3.57 et l'Opus d'Android (`opus_g`) depuis la 1.2.0. Aucun des deux codecs n'a encore été testé avec BlueCaster.

### SSC {#ssc}

- La carte **SSC** correspond au codec de Samsung pour les Galaxy Buds. SSC signifie Samsung Scalable Codec ; Samsung appelle les modes 24 bits Samsung Seamless Codec.
- BlueCaster n'utilise SSC que si vous le choisissez, quelle que soit la place de sa carte.
- SSC fonctionne avec les Galaxy Buds 2 (voir [Matériel vérifié](hardware#headphones)). Les autres modèles de Galaxy Buds n'ont pas encore été testés.

| Fréquence d'échantillonnage | Profondeur de bits | Débit | Avec ABR |
|:--|:--|:--|:--|
| 44,1 kHz | 16 bits | 192 kbps | descend à 128, puis à 88 kbps |
| 48 kHz | 16 ou 24 bits | 192 kbps | descend à 128, puis à 88 kbps |
| 96 kHz | 24 bits | 584 kbps | descend à 291, puis à 152 kbps |

- Sur **Auto**, SSC fonctionne en 48 kHz, et en 24 bits si les écouteurs annoncent ce mode.
- En 44,1 et 48 kHz, SSC fonctionne à 128 kbps si les écouteurs n'annoncent pas 192 kbps.
- L'**ABR** baisse le débit quand la liaison est encombrée et le remonte dès que la liaison se rétablit. Les téléphones Galaxy font de même.
- En ligne de commande, utilisez `-c ssc`. Ajoutez `--rate 96000` pour le 96 kHz.
- 192 kbps est le débit le plus élevé en 44,1 et 48 kHz. Seul le mode 96 kHz va plus haut, et uniquement avec des écouteurs qui annoncent ce mode.
- Les Galaxy Buds 2 annoncent le 44,1 et le 48 kHz en 16 bits et le 48 kHz en 24 bits, mais pas de mode 96 kHz. Avec ces écouteurs, SSC fonctionne donc en 48 kHz, 24 bits et à 192 kbps.
- BlueCaster n'est pas affilié à Samsung, et Samsung n'a pas certifié la prise en charge de SSC par BlueCaster.

### OPPO Hi-Res {#oppo-hi-res-again}

**Redemander le Hi-Res**, dans les réglages de LHDC V5, oublie ce que l'appareil a annoncé et le fait que BlueCaster a déjà fait la demande. La connexion suivante refait la demande (voir [OPPO Hi-Res](usage#oppo-hi-res)).

## Options des appareils audio {#developer-audio-options}

### Crossfeed {#crossfeed}

Avec **Développeur > Fonctionnalités > Crossfeed** activé, chaque appareil de **Périphériques audio** a un réglage **Crossfeed** sous **Égaliseur**. Le casque se rapproche du son d'enceintes : sous la fréquence du préréglage, chaque oreille entend aussi un peu de l'autre canal.

- Les préréglages sont ceux de bs2b : **Par défaut** (700 Hz, 4,5 dB), **Chu Moy** (700 Hz, 6 dB) et **Jan Meier** (650 Hz, 9,5 dB).
- **Très fort** (1000 Hz, 2 dB) et **Fort** (700 Hz, 3 dB) ajoutent davantage de l'autre canal que tous les préréglages de bs2b.
- Le volet propose un interrupteur **Crossfeed** pour l'appareil utilisé. Si vous le désactivez, le préréglage est conservé.
- Le crossfeed ne s'applique qu'aux flux stéréo. Un changement s'applique immédiatement, même pendant la lecture.

### Périphériques par défaut de Windows {#developer-default-devices}

Dans **Périphériques audio**, le mode développeur affiche deux interrupteurs qui sont toujours activés hors du mode développeur :

- **Définir comme sortie par défaut de Windows pendant la connexion**, avec un périphérique virtuel ou un périphérique audio (voir [Sortie par défaut de Windows pendant la connexion](usage#default-output-while-connected)). Windows n'a pas d'API publique pour changer le périphérique par défaut. BlueCaster utilise l'interface non documentée IPolicyConfig, comme d'autres outils de changement de périphérique audio (Windows 10 et 11).
- **Définir comme entrée par défaut de Windows pendant la connexion**, sous **Source d'entrée** : fait du côté enregistrement du câble (*CABLE Output*) le micro par défaut de Windows tant que l'appareil est connecté.

Le mode **Activé** du micro garde le micro ouvert. Une application qui enregistre un périphérique de sortie (par exemple la capture de sortie audio d'OBS) peut alors récupérer le micro à cet endroit. **Auto** ne peut pas savoir qui écoute une carte son. Sans le mode développeur, un appareil réglé sur **Activé** se comporte comme sur **Auto**.

### Tous les appareils audio dans les listes de sources {#every-audio-device}

Avec **Développeur > Fonctionnalités > Afficher tous les appareils audio dans les listes de sources** activé, les listes **Source de sortie** et **Source d'entrée** proposent tous les périphériques :

- Les sorties sans côté enregistrement (haut-parleurs, etc.) apparaissent sous **Écoute de contrôle**, puisqu'elles ne font que jouer le micro.
- Le câble 16 canaux de VB-CABLE apparaît sous le nom *CABLE Output · CABLE In 16ch* : le côté enregistrement qu'il partage, puis son propre nom.
- Le câble de la source de sortie apparaît grisé, suivi de *(utilisée comme source de sortie)*.

### Mélangeur de volume et coupure de la sortie {#volume-mixer}

Avec **Développeur > Fonctionnalités > Utiliser le mélangeur de volume** activé, BlueCaster peut couper la sortie du PC et régler le volume de chaque application.

- **Couper le son de la sortie par défaut de Windows pendant la connexion** (sur l'écran **Mélangeur de volume** ; désactivé par défaut) coupe ce périphérique pendant la diffusion et rétablit son son quand la diffusion s'arrête.
  - La coupure s'applique à toutes les sources de capture, sauf le signal de test.
  - La coupure ne change rien à ce que capture BlueCaster.
- La touche de coupure du son de Windows coupe alors plutôt le casque : BlueCaster envoie du silence. Appuyez de nouveau sur la touche pour reprendre. Le périphérique reste coupé.
- Les touches de volume, qui rétablissent aussi le son dans Windows, laissent le périphérique coupé, et le casque continue de jouer.
- Avec un appareil LE Audio, la touche de coupure du son ne fait que maintenir le périphérique coupé.
- Un périphérique que vous aviez coupé vous-même reste coupé.
- Quand le mode développeur est désactivé, la coupure ne s'applique jamais, quel que soit ce réglage.
- L'écran **Mélangeur de volume** et le volet règlent le volume de chaque application, avec ou sans la coupure. Ils continuent de fonctionner quand la sortie est coupée, alors que le mélangeur de Windows peut couper le son dans ce cas.
- Si la sortie par défaut de Windows est un périphérique virtuel, la couper peut aussi rendre le flux muet. Désactivez alors la coupure.

{: .warning }
Si BlueCaster se ferme de manière inattendue, le périphérique reste coupé. Rétablissez le son dans Windows.

## Taille max. des paquets média (par appareil) {#max-packet}

**Taille max. des paquets média** fixe la quantité maximale de données audio dans chaque paquet Bluetooth, de 679 à 1679 octets. Les appareils audio qui ont besoin d'une autre valeur peuvent ainsi avoir chacun la leur.

- Réglez-la dans **Développeur > Flux > Réglages des codecs**, un champ par appareil enregistré, ou avec `--max-packet <bytes>` en mode CLI.
- La limite propre à l'appareil audio (MTU) s'applique toujours elle aussi, et BlueCaster utilise la plus petite des deux.
- Les modifications s'appliquent à partir de la connexion suivante.
- La valeur reste enregistrée, mais n'est pas utilisée tant que le mode développeur est désactivé. La valeur par défaut s'applique alors.

**1005 (par défaut) est recommandé.**

- 1005 tient dans un paquet de bande de base Bluetooth (3-DH5).
- Des valeurs plus grandes ne réduisent la surcharge que de 1 à 2 %, et chaque paquet perdu fait alors perdre davantage d'audio.
- 679 tient dans un paquet 2-DH5. C'est le minimum accepté par LDAC.

## Limite de la file d'envoi {#send-queue-limit}

**Développeur > Flux > Réglages des codecs > Limite de la file d'envoi** fixe la durée pendant laquelle un paquet média peut attendre dans la file d'envoi avant d'être abandonné : de 50 à 2000 ms (vide = 100 ms).

- Cette limite n'ajoute elle-même aucun délai, et sur une bonne liaison, aucun paquet ne s'en approche. La limite ne réduit pas le délai sur une bonne liaison (voir [Latence](usage#latency)).
- La limite ne compte que lorsque la radio se bloque. Une limite plus courte échange alors une coupure dans le son contre moins de délai ensuite.

## Audio périmé et redémarrages du flux {#stale-audio}

- L'adaptateur abandonne un paquet média qu'il n'a pas pu livrer en 100 ms. Seul l'audio est abandonné : les messages de contrôle, l'AVRCP et les appels arrivent toujours. Un adaptateur sans cette fonction garde tous les paquets.
- La variable d'environnement `BLUECASTER_MEDIA_FLUSH_MS` fixe une autre limite, jusqu'à 1279 ms. `0` désactive l'abandon, et la limite de la file d'envoi revient à 350 ms (100 ms avec la faible latence LHDC V5).
- Si 40% ou plus de l'audio est perdu en 10 s, le flux redémarre automatiquement dès que la liaison est restée 5 s sans perte. Cela se produit au plus une fois toutes les 30 s. `BLUECASTER_RESYNC_LOSS_PCT` fixe un autre seuil, et `0` désactive le redémarrage.
- **Paquets abandonnés** dans **Diagnostic > Qualité de liaison** inclut les paquets abandonnés par l'adaptateur.

## Vérifier le flux média (bluecaster_decode) {#verify-stream}

La plupart des casques ne peuvent pas indiquer quel codec est utilisé. Une capture HCI vous permet de vérifier ce que BlueCaster a réellement envoyé.

### Enregistrer une capture {#hci-capture}

- **Diagnostic > Démarrer la capture HCI** / **Arrêter la capture HCI** enregistre un journal de paquets HCI : `hci_<date>_<time>.pklg`, à la racine du dossier des paramètres.
- Ce journal contient la négociation du codec et chaque paquet média envoyé.
- En mode CLI, `--hci-capture <file.pklg>` enregistre toute l'exécution.
- Par défaut, la capture est masquée. Elle ne contient ni audio, ni adresses Bluetooth, ni noms d'appareils, ni clés d'appairage, ni saisies au clavier ou à la souris. La taille des paquets et les horodatages sont conservés.
- **Enregistrer le paquet de diagnostic** inclut les captures masquées.
- Pour conserver l'audio pour `bluecaster_decode`, activez **Développeur > Journalisation > Conserver l’audio dans les captures HCI** avant de démarrer la capture. En mode CLI, ajoutez `--hci-capture-keep audio`.
- **Conserver les adresses, les clés et les saisies dans les captures HCI** conserve aussi les noms d'appareils. Une capture enregistrée avec l'une de ces deux options activée n'est pas incluse dans le paquet de diagnostic.
- Vous pouvez démarrer une capture avant la connexion ou pendant une diffusion.
- Si vous la démarrez pendant une connexion, BlueCaster écrit d'abord les paquets d'établissement de connexion qu'il a mémorisés (établissement des canaux L2CAP et signalisation AVDTP, y compris la négociation du codec). Le fichier reste ainsi analysable.
- Diagnostic affiche le chemin du fichier pendant l'enregistrement et après son arrêt.

{: .warning }
En LDAC 990 kbps, une capture grossit d'environ 0,5 Go par heure. Ne capturez que le temps nécessaire.

### Vérifier une capture {#check-capture}

Ouvrez la capture dans Wireshark, ou vérifiez-la avec l'outil de développement `bluecaster_decode` (compilé depuis les sources, voir [Compilation](building)) :

```
bluecaster_decode "%APPDATA%\BlueCaster\hci_20260925_120000.pklg" -o C:\temp\check
```

L'outil suit la signalisation AVDTP (SET_CONFIGURATION / RECONFIGURE, et son acceptation par le casque). Il extrait les paquets média envoyés par BlueCaster et les vérifie par rapport à la configuration négociée :

| Codec | Ce qui est vérifié | Sortie |
|:------|:-------------------|:-------|
| SBC, SBC XQ, FastStream, AAC, aptX, aptX HD, aptX LL, Opus, Opus 05, SSC | Décodage complet avec les décodeurs de référence ; paramètres des trames par rapport à la configuration ; nombre de trames dans l'en-tête de charge utile média | `<prefix>.<n>.<codec>.wav` à écouter |
| LDAC | En-têtes de trame uniquement (mot de synchronisation, fréquence d'échantillonnage, mode de canal, longueur de trame), nombre de trames, débit. Il n'existe aucun décodeur LDAC open source | Rapport uniquement |
| LHDC V5 | En-têtes de trame uniquement (nombre de trames dans l'en-tête de charge utile média, numéros de séquence), débit. Il n'existe aucun décodeur open source | Rapport uniquement |
| aptX Adaptive | Son propre en-tête RTP (horodatage en nombre d'échantillons, mode de latence) et l'en-tête de paquet du codec uniquement. Il n'existe aucun décodeur open source | Rapport uniquement |

- `bluecaster_decode --le-audio` fait de même pour une capture LE Audio (LC3 sur CIS).
- Pour chaque flux, l'outil signale aussi les trous dans les numéros de séquence RTP, la vitesse d'avancement de l'horodatage RTP, le débit, et le nombre de paquets ACL que le contrôleur Bluetooth a signalés comme terminés.
- La dernière ligne est `RESULT: OK` ou `RESULT: PROBLEMS FOUND` (code de sortie 0 ou 1).

{: .note }
Cela montre ce que BlueCaster a envoyé, et que ces données sont valides pour le codec négocié. Comme un récepteur ne peut décoder que le codec négocié, un son correct dans le casque et un rapport sans erreur montrent de façon solide que le codec est réellement utilisé.

## Onglet Radio et mode Combiné {#radio-and-blend}

### L'onglet Radio {#radio-tab}

**Diagnostic > Radio** dessine la carte des canaux que l'adaptateur indique pour la liaison (Read AFH Channel Map). Vous voyez où la liaison rencontre des interférences, même sur un PC sans Wi-Fi.

- Les canaux en rouge sont ceux que l'AFH de l'adaptateur a écartés.
- Quand la plus grande partie d'un canal Wi-Fi est rouge, l'onglet indique ce canal.
- Les canaux que BlueCaster a demandé à l'adaptateur d'éviter (Auto ou Manuel, voir [Éviter les canaux Wi-Fi](usage#avoid-wifi)) sont encadrés.

En mode développeur, **Analyser** demande à Windows une nouvelle analyse Wi-Fi et dessine chaque réseau 2,4 GHz au-dessus de la bande, d'autant plus haut que son signal est fort.

- Depuis Windows 11 24H2, cette liste compte comme une donnée de localisation. Windows peut demander l'accès à la position et, si **Autoriser les applications de bureau à accéder à votre position** est désactivé, ne renvoie aucune liste.
- L'analyse ne change pas l'AFH : Auto n'évite toujours que le canal du PC lui-même (voir [Éviter les canaux Wi-Fi](usage#avoid-wifi) pour savoir pourquoi).

En mode développeur, la fiche de l'appareil affiche aussi **Fabricant indiqué** : le fabricant que le casque indique. Il s'agit souvent du fabricant de sa puce Bluetooth plutôt que de la marque. Le journal l'enregistre à chaque connexion. En nous le signalant, vous aidez BlueCaster à reconnaître plus de casques.

### Combiné {#afh-blend}

Avec **Développeur > Adaptateur > Mode combiné pour éviter les canaux Wi-Fi** activé, **Éviter les canaux Wi-Fi** propose aussi **Combiné**, avec **Légère**, **Moyenne** ou **Forte**. Combiné évite ce qu'Auto évite, plus les canaux Bluetooth où deux indices signalent des interférences :

- Les réseaux Wi-Fi captés à moins de 11 MHz, pris en compte à partir de -90 dBm, et pleinement à -50 dBm.
- La fréquence à laquelle l'adaptateur lui-même a écarté le canal dans ses cartes de canaux récentes.

| Réglage | Canaux toujours utilisés (sur 79) |
|:--------|:----------------------------------|
| **Légère** | 56 |
| **Moyenne** | 48 |
| **Forte** | 40 |

- Plus le réglage est strict, plus un canal est vite évité, et moins il reste de canaux toujours utilisés.
- Avec Légère ou Moyenne, un réseau fort ne suffit pas à lui seul si l'adaptateur continue d'utiliser le canal sans problème.
- Tant que Combiné est actif, BlueCaster recherche les réseaux Wi-Fi toutes les 2 minutes. Cette recherche nécessite l'accès à la position, comme **Analyser**. Sans cet accès, seule la carte de l'adaptateur décide.
- Si cet interrupteur ou le mode développeur est désactivé, Combiné fonctionne comme Auto.
- Dans `settings.json` et avec `--afh`, les valeurs sont `blend-mild`, `blend-medium` et `blend-strong`.

{: .warning }
Combiné n'a pas encore été mesuré avec de vrais adaptateurs et peut rendre la liaison moins bonne qu'Auto. Comparez-le avec le [test avec récepteur pair](#receiver) avant de le garder.

## Test avec récepteur pair (tools/linux_sink) {#receiver}

La vue de qualité de liaison montre ce que BlueCaster envoie. Pour voir ce qui arrive réellement, lancez `tools/linux_sink/bluecaster_sink.py` sur un second PC sous Linux.

- Le récepteur pilote directement l'adaptateur Bluetooth ordinaire de ce PC (l'adaptateur intégré convient ; Bumble via le canal utilisateur HCI).
- Il sert de récepteur A2DP pour tous les codecs, LDAC compris.
- Il mesure chaque paquet média qui arrive et fournit les statistiques sur le réseau.

### En ligne de commande {#receiver-cli}

1. Copiez le dossier `tools/linux_sink` sur le PC Linux. Le dossier seul suffit.
2. Sur le PC Linux, lancez :

   ```bash
   sh setup.sh      # une fois : bibliothèques de décodage, environnement Python (Ubuntu / Debian, Python 3.11+)
   sudo sh run.sh   # démarrer le récepteur (root : il prend l'adaptateur Bluetooth)
   ```

3. Sur le PC Windows, quittez BlueCaster (zone de notification > **Quitter**) et lancez :

   ```bash
   bluecaster-core.exe --cli --remote-sink auto -c ldac --test-tone
   ```

- `--remote-sink auto` trouve le récepteur sur le réseau local, et diffuse vers son adaptateur Bluetooth sauf si `-d` désigne un autre appareil.
- `--remote-sink <host[:port]>` désigne le récepteur au lieu de le rechercher.
- Sans `--test-tone`, le test envoie l'audio du système.
- Les statistiques du récepteur s'affichent toutes les 5 secondes et à la fin :
  - débit
  - paquets perdus et en retard (numéros de séquence RTP)
  - gigue et trous
  - coupures et sauts d'un tampon de lecture modélisé
  - erreurs de flux / de décodage
  - le RSSI au niveau du récepteur, relatif à sa plage de réception idéale : 0 = correct, négatif = trop faible

### Depuis la fenêtre {#receiver-window}

Inutile de quitter quoi que ce soit au préalable : la fenêtre utilise le BlueCaster en cours d'exécution.

1. Ouvrez **Outils > Choisir les outils** et activez **Test avec récepteur pair**, puis ouvrez **Outils > Test avec récepteur pair**.
2. Laissez **Récepteur** vide pour trouver le récepteur sur le réseau local, ou saisissez son adresse. **Connecter** se connecte à ses statistiques.
3. Choisissez le codec, ses réglages et la source (**Signal de test** ou **Audio système**). Si nécessaire, réglez le MTU L2CAP et le tampon de lecture que propose le récepteur.
4. Cliquez sur **Démarrer**. Le test vérifie chaque étape et affiche ce que ce PC a envoyé à côté de ce que le récepteur a compté.

### Lire les résultats {#receiver-results}

- Les deux côtés comptent les paquets d'un flux à partir de son premier paquet, ce qui permet de comparer les paquets envoyés et reçus : les deux nombres doivent être égaux.
- Le Bluetooth retransmet les paquets radio perdus à l'intérieur des contrôleurs. L'adaptateur abandonne l'audio qu'il n'a pas pu livrer en 100 ms (voir [Audio périmé et redémarrages du flux](#stale-audio)).
- Une mauvaise liaison radio se traduit donc par des trous, de la gigue et des coupures au niveau du récepteur, et par des paquets abandonnés du côté émetteur.
- Aucun des deux côtés ne voit combien de fois les contrôleurs retransmettent.
- Les transmissions abandonnées de l'adaptateur ne comptent que les paquets qu'il a abandonnés. Elles restent normalement à 0, puisque BlueCaster n'abandonne pas de paquets.

Remarques :

- Tant que l'outil fonctionne, l'adaptateur du récepteur n'est pas disponible pour la pile Bluetooth de ce PC.
- La découverte utilise une diffusion UDP sur le port 51201 : les deux PC doivent donc être sur le même segment réseau. Sinon, saisissez l'adresse.
- Voir `tools/linux_sink/README.md` pour toutes les options et le protocole des statistiques.

## Services et clés d'association {#shared-pairing}

Avec **Développeur > Débogage > Afficher les services** activé, un appareil enregistré a une étiquette **Services** dans **Périphériques audio**.

- Pour une entrée LE Audio, l'étiquette liste les services GATT que l'appareil avait à sa dernière connexion, sans clés.
- Pour un appareil classique, l'étiquette affiche les clés d'association (si **Afficher les clés d'association** est activé) et la liste des services.

### Clés d'association {#pairing-keys}

Avec **Développeur > Débogage > Afficher les clés d'association** activé, la section **Clés d'association** vient en premier, repliée jusqu'à ce que vous cliquiez dessus. C'est un tableau **Nom** / **Valeur**, comme les services :

| Nom | Valeur |
|:-----|:------|
| **Link Key** | La clé de liaison que BlueCaster garde pour l'appareil, avec son type |
| **Long Term Key (LTK)** | La clé LE de l'appareil, avec sa taille (p. ex. *Taille de clé 16*) |
| **Identity Resolving Key (IRK)** | L'autre clé LE de l'appareil |

D'où viennent les clés LE :

- Les clés LE découlent de la clé de liaison. BlueCaster les demande à l'appareil juste après l'association, ou à la connexion suivante s'il était associé auparavant (une fois par appareil à chaque démarrage du Bluetooth).
- Les deux côtés dérivent la Long Term Key de la clé de liaison (dérivation de clés entre transports), et l'appareil envoie son Identity Resolving Key.
- Seuls les appareils compatibles fournissent les clés LE, et uniquement sur une connexion que BlueCaster dirige (en général une connexion qu'il a ouverte). LE Audio n'a pas besoin d'être activé.
- Une clé que BlueCaster n'a pas affiche **Non disponible**, jamais une valeur inventée.
- S'il manque les clés LE, une ligne sous les clés en donne la raison : pas encore demandées (BlueCaster ne les demande que sur une connexion qu'il ouvre), ou la réponse de l'appareil (ne peut pas les fournir, refus, pas de réponse).

Copier les clés :

- Les clés sont affichées dans l'ordre d'envoi de Bluetooth (octet de poids faible en premier).
- Windows n'enregistre pas le type d'une clé : une clé importée de Windows reçoit donc le type 4.
- Le bouton de copie à côté d'une clé la copie. Vous pouvez par exemple donner à un autre système du même PC la même association avec le même adaptateur.

{: .warning }
Toute personne qui possède ces clés peut se faire passer pour l'appareil. Ne les partagez pas.

### Services {#services}

- Sous les clés (ou seuls, si **Afficher les clés d'association** est désactivé), l'étiquette liste les services que l'appareil propose, sous forme de tableau **Nom** / **GUID**.
- **Nom** est le nom Bluetooth, sinon celui que donne l'appareil, sinon le nom d'un fabricant connu, comme Qualcomm GAIA ou Google Fast Pair. **Service inconnu** s'affiche s'il n'y en a aucun.
- BlueCaster demande la liste pendant que l'appareil est connecté. Sinon, l'étiquette affiche la liste de sa dernière connexion.

## Encodeur aptX Adaptive {#aptx-adaptive-encoder}

- L'encodeur est l'encodeur aptX Adaptive en Rust pur d'[AKS-Logic/aptx-adaptive-linux](https://github.com/AKS-Logic/aptx-adaptive-linux) (MIT).
- L'amont le décrit comme une réimplémentation en salle blanche dont les tables numériques ont été reconstituées à partir de binaires Qualcomm distribués, obtenus légalement, et de captures radio. Aucun code, SDK ni binaire de Qualcomm n'est inclus (voir [Licences](licenses)).
- L'aptX Adaptive réussit les tests unitaires, la suite de tests bit à bit de l'amont et le test de bout en bout avec le récepteur Bluetooth virtuel (`tools/emu`).
- Le test de bout en bout vérifie l'en-tête RTP, la taille des paquets et les types de trames. L'audio n'est pas décodé, faute de décodeur ouvert.
- L'amont indique que l'encodeur fonctionne sous Linux / PipeWire avec les Bose QuietComfort Ultra (1re génération) et B&W Px7 S2e à 48 kHz, en Haute et en Faible latence.

## Remarques sur l'implémentation des codecs {#codec-implementation}

- **aptX HD et aptX Low Latency** suivent les implémentations d'Android / PipeWire et réussissent les tests d'aller-retour encodage/décodage.
- **LHDC V5** : BlueCaster utilise un portage en C de l'encodeur LHDC V5 que Google a ajouté à Android 17 (AOSP, Apache-2.0). Ce portage produit exactement les mêmes bits que l'encodeur Rust d'AOSP, et la signalisation A2DP suit `a2dp_vendor_lhdcv5` d'Android. LHDC V2/V3 et le mode sans perte « LHDC-RAW » n'ont pas d'encodeur open source.
- **aptX Adaptive** : voir [Encodeur aptX Adaptive](#aptx-adaptive-encoder). La Faible latence utilise 270 kbps sur les récepteurs R2. Le 96 kHz nécessite un récepteur R2 qui annonce 96 kHz. La Faible latence n'utilise jamais le 96 kHz, et Auto diffuse en 48 kHz. Choisissez l'aptX Adaptive avec `-c aptxad` en ligne de commande.
- **Opus** : codec propriétaire Opus A2DP d'Android (Android 13+, identifiant fabricant 0x000000E0 Google), trames de 20 ms, libopus 1.6.1. 256 kbps en stéréo, comme le demande Android (Standard 192, Mobile 128 kbps). Réussit le test de bout en bout avec un récepteur virtuel.
- **SBC XQ** utilise le double canal, avec un bitpool de 43 à 48 kHz (552 kbps), et nécessite un récepteur dont le SBC permet le double canal avec un bitpool de 29 ou plus.
- **FastStream** réussit le test de bout en bout avec un récepteur virtuel.

## Plateformes prises en charge {#platform-support}

| Composant | Windows 10 (x64 / ARM64) | Windows 11 (x64 / ARM64) | Linux (Ubuntu) |
|:----------|:----------------:|:----------------:|:--------------:|
| **BlueCaster** (fenêtre, zone de notification, CLI) | ✅ (pas encore essayé sur du vrai matériel) | ✅ | ❌ |
| [Compilation depuis les sources](building) (Rust, Visual Studio 2022+) | ✅ | ✅ | ❌ |
| `bluecaster_decode` (vérificateur de flux) | ✅ | ✅ | ❌ |
| Test de bout en bout `tools/emu/run_test.py` | ✅ | ✅ | ❌ |
| Adaptateur virtuel `tools/emu/emu_vhci.py` | ❌ | ❌ | ✅ |
| [Récepteur de mesure](#receiver) `tools/linux_sink` | ❌ | ❌ | ✅ |

- Les outils Linux nécessitent Python 3.11 ou ultérieur (vérifié sur Ubuntu 26.04).
- `setup.sh` cible Ubuntu / Debian. Sur les autres distributions, installez les paquets à la main.

## Détails sur les adaptateurs {#adapter-details}

- **Intel AX211** : le chargement du firmware depuis le bootloader prend 1,5–1,7 s. `ibt-0180-0041` correspond à la variante 0x1B, `ibt-1040-0041` à la variante 0x19.
- **Intel 7260 / 3160 / 7265 / 3165 / 3168** : BlueCaster applique le correctif `ibt-hw-*.bseq` correspondant, tiré de `intel/` dans linux-firmware, s'il est présent.
- **Broadcom** : BlueCaster détecte aussi les adaptateurs qui annoncent la classe fabricant `FF/01/01` au lieu de la classe Bluetooth `E0/01/01` (dongles OEM BCM20702).
- **Actions ATS2851** : l'adaptateur annonce des commandes qu'il ne prend pas en charge. BlueCaster les masque.
- **Dongle « Realtek Bluetooth 6.0 » (0BDA:A760)** : annonce la sous-version LMP 0x8761.
- **Firmware Realtek** : si linux-firmware n'a pas de fichier de configuration pour une puce, **Télécharger le firmware** enregistre un `_config.bin` vide, et la puce utilise ses propres réglages. BlueCaster vérifie chaque fichier avec son empreinte SHA-256 attendue.
- **LE Audio sur le MediaTek MT7925** (expérimental) n'a diffusé du son que dans certains essais.

## Matériel de test {#test-equipment}

| Quoi | Configuration | Codecs | Résultat |
|:--|:--|:--|:--|
| Récepteur de mesure [`tools/linux_sink`](#receiver) | TP-Link UB500 → Ubuntu 26.04 (Intel AX201) par radio | SBC, AAC, aptX, aptX HD, aptX LL, LDAC | ✅ Reçu sans perte |
| Liaison virtuelle `tools/emu` (Bumble) | Sans radio | Tous les codecs, et LE Audio | ✅ Le test de bout en bout réussit |

## Toutes les options {#all-options}

Toutes les options de `bluecaster-core.exe --cli` (utilisation de base : [Mode CLI](usage#cli-mode)) :

| Option | Description |
|:-------|:------------|
| `-d <addr>` | Adresse Bluetooth du casque / du récepteur (`AA:BB:CC:DD:EE:FF` ; par défaut : le premier appareil audio associé à Windows) |
| `--device-name <name>` | Le nom de l'appareil, avec `-d`, comme pour un appareil enregistré |
| `--noise-control <mode>` | Écouteurs avec contrôle du bruit : passe à ce mode de contrôle du bruit (`off`, `anc`, `transparency`, `adaptive`) dès que les écouteurs le prennent en charge |
| `-l` | Lister les appareils Bluetooth associés à Windows et quitter |
| `-u <adapter>` | L'adaptateur USB à utiliser lorsque plusieurs ont WinUSB : ID d'instance, chemin du périphérique ou `VID:PID` (p. ex. `0bda:8771`) |
| `-c <codec>` | `ldac`, `aptxhd`, `aptxll`, `aptx`, `aptxad`, `aac`, `sbcxq`, `sbc`, `lhdcv5`, `opus`, `opus05`, `ssc`, `faststream`, `auto` (par défaut : `auto`) |
| `-q <mode>` | Qualité : `hq` (Haute, par défaut) ; LDAC et LHDC V5 aussi `sq` (Moyenne) et `mq` (Basse), LHDC V5 aussi `mhq` (Moyenne-haute) ; aptX Adaptive aussi `ll` (Faible latence). Les autres codecs traitent tout niveau comme `hq` |
| `-a` | ABR (LDAC, LHDC V5 et aptX Adaptive ; SBC / SBC XQ : bitpool adaptatif) |
| `--fallback` | Si le casque ne propose pas le codec `-c`, se replier sur le meilleur codec qu'il propose, comme l'application, au lieu de s'arrêter avec une erreur |
| `-m <mode>` | Mode de capture : `loopback` (par défaut), `virtual`, `app` |
| `--audio-device <id>` | Périphérique de rendu pour `-m virtual` |
| `--app <exe>` | Exécutable pour `-m app` (p. ex. `spotify.exe`) |
| `--headset-mic` | Micro du casque (voir [Source d'entrée](usage#input-source)) : joue le micro du casque dans `--mic-output` ; pendant ce temps, un appareil classique joue en qualité d'appel. Avec `--le-audio`, utilise la configuration LE Audio qui transporte aussi le micro |
| `--mic-output <nom>` | Le périphérique de sortie dans lequel le micro est joué, par une partie de son nom (p. ex. `"CABLE Input"` ; par défaut : la sortie par défaut de Windows), ou un fichier `.wav` à écrire |
| `--voice-codec <cvsd\|msbc\|lc3_swb>` | Avec `--headset-mic`, un appareil classique : le meilleur codec d'appel à utiliser (le suivant de moindre qualité si le casque ne le prend pas en charge ; par défaut : le meilleur pris en charge des deux côtés) |
| `--mic-rate <Hz>` | Avec `--headset-mic --le-audio` : la fréquence d'échantillonnage du micro (p. ex. `16000` ; si le casque ne la prend pas en charge, la première fréquence qu'il prend en charge est utilisée) |
| `--mic-gain <dB>` | Avec `--headset-mic` : le gain du micro (de -12 à 24 ; 0 par défaut) |
| `--mic-noise-suppression` | Avec `--headset-mic` : réduit le bruit du micro |
| `--rate <hz>` | Fréquence d'échantillonnage de la capture (par défaut : 48 kHz, ou une autre fréquence annoncée par l'appareil s'il n'a pas 48 kHz) |
| `--bits <16\|24>` | Profondeur de bits (par défaut : 24 lorsque le codec le permet) |
| `--max-packet <bytes>` | Taille max. des paquets média, 679-1679, 1005 par défaut (voir [Taille max. des paquets média](#max-packet)) |
| `--sbc-blocks <n>`, `--sbc-subbands <n>`, `--sbc-alloc <method>`, `--sbc-bitpool <n>` | Structure des trames SBC / SBC XQ : blocs 4/8/12/16 (16 par défaut), sous-bandes 4/8 (8 par défaut), allocation `loudness` (par défaut) ou `snr`, bitpool (par défaut : selon la qualité ; au-delà de 53, nécessite `--unlisted-options`) |
| `--sbc-mode <mode>` | Mode de canal SBC : `joint_stereo` (par défaut), `stereo`, `mono` (le double canal est `-c sbcxq`) |
| `--afh <auto\|off\|6,11>` | Classification des canaux AFH par l'hôte (voir [Qualité de liaison et AFH](usage#link-quality)) |
| `--remote-sink <host[:port]\|auto>` | Afficher ce que reçoit le récepteur pair ; sans `-d`, diffuser vers ce récepteur (voir [Test avec récepteur pair](#receiver)) |
| `--scan [seconds]` | Lister les appareils à proximité et quitter (10 secondes par défaut) |
| `--probe` | Enregistrer dans `logs\probe\` ce que l'adaptateur répond aux commandes de lecture et quitter, pour les adaptateurs que BlueCaster ne peut pas encore utiliser (voir [Ajouter la prise en charge d'une puce](chip-support)) |
| `--script <file>`, `--allow-writes` | Exécuter un script de puce sur l'adaptateur, enregistrer son rapport et quitter ; `--allow-writes` laisse s'exécuter les lignes susceptibles de modifier la puce (voir [Ajouter la prise en charge d'une puce](chip-support#chip-scripts)) |
| `-h` | Afficher l'aide. L'aide liste aussi les options LE Audio |
| `--services` | Lister, une fois le flux lancé, les services que l'appareil indique en SDP |

### Options LE Audio {#le-audio-cli}

`bluecaster-core.exe --cli -h` liste toutes les options LE (voir [LE Audio](usage#le-audio)) :

| Option | Description |
|:-------|:------------|
| `--le-audio -d <adresse>` | Diffuser vers un appareil LE Audio |
| `--le-device <adresse>` | Ajouter un autre appareil du groupe (le second écouteur) |
| `--le-scan` | Lister les appareils LE Audio à proximité |
| `--le-low-latency` / `--le-preset <nom>` | Choisir la configuration |

### Options pour le développement et les tests {#cli-dev-options}

Voir [Compilation](building#emu).

| Option | Description |
|:-------|:------------|
| `--hci-tcp <host:port>` | Un contrôleur virtuel via TCP au lieu de l'adaptateur WinUSB |
| `--test-tone` | 1 kHz à gauche / 1,5 kHz à droite au lieu de l'audio capturé |
| `--duration <s>` | Arrêt après ce nombre de secondes |
| `--sessions <n>` | Diffuser n fois de suite, comme Déconnecter / Connecter dans l'application |
| `--restart` | Avec `--sessions` : redémarrer le Bluetooth entre les sessions |
| `--listen-idle` | Avant la première session, démarrer le Bluetooth et attendre que le casque se connecte de lui-même au PC |
| `--restart-on-link` | Relancer la session dès que sa liaison est établie, comme lorsqu'un réglage change pendant la connexion |
| `--wait-off` | Éteindre le casque ne met pas fin à l'exécution |
| `--eq <Hz>:<dB>[:<Q>[:<type>]],...` | L'égaliseur activé avec ces points ; type `peak`, `lowshelf`, `highshelf`, `highpass` ou `lowpass` |
| `--hci-capture <file.pklg>` | Capture HCI de toute l'exécution |
| `--hci-capture-keep <what>` | Ce que la capture conserve : `audio`, `private` (adresses, noms, clés, saisies) ou `all` |

### Sans --cli {#without-cli}

- Sans `--cli`, `bluecaster-core.exe` s'exécute comme programme résident et lance aussi la fenêtre.
- `--background` ne lance que l'icône de la zone de notification. **Démarrer avec Windows** l'utilise lorsque **Démarrer dans la zone de notification** est activé.
- `bluecaster-core.exe --quit` demande à un BlueCaster en cours d'exécution d'arrêter la diffusion et de quitter. Le programme d'installation l'utilise.
- `bluecaster-core.exe --resync` redémarre le flux d'un BlueCaster en cours d'exécution, comme **Réinitialiser le retard audio**.

## Fichiers de paramètres {#settings-files}

- BlueCaster garde une entrée par appareil dans `profiles.json` : le codec de l'appareil, les réglages de chaque codec et son ordre des codecs. Dans ce fichier, l'entrée s'appelle « *appareil* | *codec* ». La fenêtre et le menu de la zone de notification n'affichent que le nom de l'appareil.
- `settings.json` contient les paramètres de l'application, par exemple **Éviter les canaux Wi-Fi** sous `"afh"`.
- **Démarrer avec Windows** est la valeur `BlueCaster` sous `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`. Sa donnée est `"<folder>\bluecaster-core.exe"`, suivie de `--background` lorsque **Démarrer dans la zone de notification** est activé. Pour désactiver le réglage à la main, supprimez cette valeur.
