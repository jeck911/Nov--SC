# Nova

Copilote vocal gratuit et non officiel, compatible avec Star Citizen (Alpha 5.0). Nova affiche l'état de ton vaisseau, discute avec toi en français et exécute les actions que tu lui demandes.

> This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games.

![Nova à bord d'un vaisseau, en mode simulé](docs/vaisseau.png)

## Ce que fait Nova

- **Elle affiche** l'état du vaisseau (boucliers par zone, pannes, armes, leurres, voyage quantum) ou du personnage, les alertes et le contrat suivi, grâce à la télémétrie officielle du jeu.
- **Elle t'écoute** pendant que tu maintiens un bouton : clavier, souris, manette ou HOTAS.
- **Elle agit seulement si tu le demandes**, par un bouton ou à voix haute, comme « sors le train d'atterrissage ». Éjection, sortie d'urgence, autodestruction et largage demandent de dire « confirme ».
- **Elle discute** avec une IA qui tourne sur ton PC. Cette IA ne peut lancer aucune action.

## Ses limites

- Windows 10 ou 11, 64 bits.
- Environ 0,8 Go de disque et 0,7 Go de mémoire pour la voix, mise en pause quand elle ne sert pas. La discussion libre est facultative et éteinte au départ : elle demande 3 Go de plus sur le disque et 2,5 Go de mémoire libre (6 Go pour qu'elle soit plus rapide). Elle travaille sur le processeur, pas sur la carte graphique.
- Le jeu ne donne ni les munitions ni les missiles restants, et ne permet pas à Nova de tirer, de choisir un missile ou de réparer.
- L'IA est petite : elle peut mal comprendre ou se tromper sur le jeu.
- Nova en est à ses débuts : elle n'a pas encore été essayée sur beaucoup de PC. Une mise à jour du jeu peut l'empêcher de marcher.

## Tes données

- Les données brutes du jeu et ta voix restent sur ton PC. Le son du micro n'est jamais enregistré.
- Nova écrit sur ton PC, dans des fichiers texte, tes souvenirs, vos 50 derniers échanges et un journal de 1 000 lignes. Tu peux les lire et les effacer dans Réglages.
- Ta phrase secrète et ta clé ElevenLabs sont gardées dans le coffre de Windows, seulement si tu les enregistres.
- Nova va sur Internet pour télécharger ses modèles une fois (Hugging Face), pour regarder à chaque démarrage si une mise à jour existe sur GitHub (elle ne s'installe que si tu cliques), pour les composants Visual C++ s'ils manquent (Microsoft) et, si tu choisis ElevenLabs et que tu l'acceptes, pour lui envoyer les phrases que Nova doit dire (elles peuvent contenir des infos de ta partie, comme « Bouclier droit à 38 % »), avec ta clé et la voix choisie. Les données brutes du jeu, le son de ton micro et ta phrase secrète ne lui sont jamais envoyés, ni les fichiers de ta mémoire et de ton journal.

**Aide et vie privée :** serveur Discord =SEPT=, https://discord.gg/9xQUyYUkmh

## Installer

1. Télécharge `Nova-installateur.exe` dans [Releases](../../releases) et lance-le. L'installateur n'est pas signé : Windows affiche un avertissement. Son empreinte SHA-256 est indiquée avec chaque version.
2. Ouvre Nova et clique sur « Télécharger ».
3. Dans le jeu, ouvre Options > Comms, FOIP, VR & Head Tracking.
4. Mets « Game Telemetry » et « Game Telemetry Actions » sur Yes, et laisse « Local Services Access » sur Local Only.
5. Copie « Game Telemetry Passphrase » et colle-la dans Nova. Ne la donne à personne.

Le mode simulé permet d'essayer Nova sans le jeu.

## Voix

Nova a douze voix françaises intégrées, qui parlent sans Internet ni carte graphique. Nova douce, Nova vive et Nova homme sont des voix inventées. Les neuf autres viennent de vraies personnes : Estelle et Théo de voix données au domaine public (CC0) et publiées par Kyutai, Camille, Louise, Juliette, Manon, Marc, Antoine et Julien de lectures du jeu de données CML-TTS (CC BY 4.0), transformées en voix pour Nova. Ces prénoms sont inventés, et ces personnes n'approuvent pas Nova. « Voix de Nova » propose aussi les voix de Windows, [Voicebox](https://voicebox.sh) et ElevenLabs avec ta propre clé : Nova dit alors tout avec cette voix, et reprend une voix incluse si Internet ou les crédits manquent. Le volume et le bouton muet sont sous Nova.

## Licences

Nova est gratuite et non commerciale. Elle utilise :

| Élément | Licence |
|---|---|
| SDK Star Citizen de Cloud Imperium Games, dans `sdk/` | [Star Citizen Developer Terms and Licence](sdk/LICENSE) |
| [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) de Kyutai (voix) | Programme MIT, modèle français CC BY 4.0, avec des usages interdits (voir les conditions de l'installateur) |
| Qwen3-TTS (création des trois voix de Nova) | Apache 2.0 |
| Voix [Estelle et Théo](https://huggingface.co/kyutai/tts-voices), publiées par Kyutai | CC0 |
| Sept voix tirées de [CML-TTS](https://huggingface.co/datasets/ylacombe/cml-tts), modifiées | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| Qwen3 4B (IA) | Apache 2.0 |
| Whisper, whisper.cpp, llama.cpp | MIT |
| Bibliothèques Rust | [Liste et textes](licences/) |

Les images de Nova ont été générées avec ChatGPT.

Les logos des constructeurs viennent du [Fan Kit officiel](https://robertsspaceindustries.com/en/fankit) et ne sont pas modifiés, seulement réduits pour l'affichage. Ils ne sont pas dans ce dépôt et ne sont pas couverts par ses licences : pour les afficher dans ta propre version, accepte l'accord du Fan Kit et place-les dans `ui/logos/`. Sans eux, Nova affiche les initiales du constructeur.

> This site is not endorsed by or affiliated with the Cloud Imperium or Roberts Space Industries group of companies. All game content and materials are copyright Cloud Imperium Rights LLC and Cloud Imperium Rights Ltd.. Star Citizen®, Squadron 42®, Roberts Space Industries®, and Cloud Imperium® are registered trademarks of Cloud Imperium Rights LLC. All rights reserved.
>
> Star Citizen®, Roberts Space Industries® and Cloud Imperium® are registered trademarks of Cloud Imperium Rights LLC

## Compiler

Place d'abord `protoc.exe` ([Protocol Buffers](https://github.com/protocolbuffers/protobuf/releases)) dans `tools/`.

```powershell
cargo test
cargo build --release
```

L'exécutable est créé dans `target\release\Copilot.exe`.

Pour créer l'installateur :

```powershell
npx @tauri-apps/cli@2 build --config installateur/tauri.installateur.json
```

Le dossier `moteurs/` n'est pas dans le dépôt. Il faut y mettre les programmes de llama.cpp (`ia`), whisper.cpp (`ecoute`) et Pocket TTS (`voix`), avec leurs licences, les réglages et les douze voix. L'installateur contient Nova et ces moteurs. Le modèle de la voix (0,7 Go) est téléchargé au premier lancement, ceux de la discussion (3 Go) seulement si on l'allume.

## Organisation

| Dossier | Contenu |
|---|---|
| `src/view.rs` | Lecture des trames et alertes |
| `src/actions.rs` | Raccourcis affichés |
| `src/commands.rs` | Phrases comprises à l'oral et réponses |
| `src/listen.rs`, `src/speak.rs`, `src/tts.rs` | Micro, voix, voix intégrée |
| `src/motors.rs`, `src/setup.rs` | Moteurs de l'IA et de l'écoute, téléchargement au premier lancement |
| `src/brain.rs` | Discussion avec l'IA locale |
| `src/keys.rs` | Raccourci pour parler |
| `src/sim.rs` | Mode simulé |
| `src/main.rs` | Fenêtre et connexion |
| `ui/` | Interface, avec les poses de Nova |
| `sdk/` | Extrait non modifié du SDK Star Citizen 5.0.4 de CIG, sous sa licence (`sdk/LICENSE`) |
| `tools/protoc.exe` | Compilateur Protocol Buffers, utilisé seulement pour compiler |

À chaque nouvelle version du jeu, il faut remplacer `sdk/` par le SDK correspondant et recompiler.
