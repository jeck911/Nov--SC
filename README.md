# Trix

Copilote vocal gratuit et non officiel, compatible avec Star Citizen (Alpha 5.0). Trix affiche l'état de ton vaisseau, discute avec toi en français et exécute les actions que tu lui demandes.

**Légère :** Trix est écrite en Rust et prend peu de ressources. Sa voix et son IA ne se servent pas de la carte graphique, qui reste pour le jeu. Seule la discussion avec l'IA, facultative et éteinte au départ, demande plus de mémoire.

> This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games.

## Installer

<a href="https://github.com/jeck911/TRIX--SC/releases/latest/download/Trix-installateur.exe"><img src="docs/telecharger.svg" alt="Télécharger Trix pour Windows" width="460"></a>

> [!IMPORTANT]
> Utilise ce bouton, **pas** le bouton vert « Code » ni « Download ZIP » : ils donnent le code source, pas le programme.

1. Lance `Trix-installateur.exe`. Il n'est pas signé : Windows affiche un avertissement. Son empreinte SHA-256 est indiquée avec [chaque version](https://github.com/jeck911/TRIX--SC/releases/latest).
2. Ouvre Trix : au premier lancement, elle télécharge sa voix et te pose trois questions (voix, bouton pour parler, discussion). Tout se change ensuite dans « Réglages ».
3. Dans le jeu, ouvre Options > Comms, FOIP, VR & Head Tracking.
4. Mets « Game Telemetry » et « Game Telemetry Actions » sur Yes, et laisse « Local Services Access » sur Local Only.
5. Copie « Game Telemetry Passphrase » et colle-la dans Trix. Ne la donne à personne.

Le mode simulé permet d'essayer Trix sans le jeu.

![Trix à bord d'un vaisseau, en mode simulé](docs/vaisseau.png)

## Ce que fait Trix

- **Elle affiche** l'état du vaisseau (boucliers par zone, pannes, armes, leurres, navigation, azimut, voyage quantum) et du personnage (santé, faim, soif, CrimeStat), les alertes et le contrat suivi, grâce à la télémétrie officielle du jeu.
- **Elle connaît les prix** des marchandises, grâce à UEX (relevés par des joueurs, sans garantie) : « Trix, où vendre du titane ? » donne le meilleur prix de chaque système et le lieu le plus proche. L'onglet Commerce classe les lieux de vente pour ce que tu transportes, que tu indiques toi-même : le jeu ne le dit pas.
- **Elle t'écoute** pendant que tu maintiens un bouton : clavier, souris, manette ou HOTAS.
- **Elle agit seulement si tu le demandes**, par un bouton ou à voix haute, comme « sors le train d'atterrissage ». Éjection, sortie d'urgence, autodestruction et largage demandent de dire « confirme ».
- **Elle discute** avec une IA qui tourne sur ton PC. Cette IA ne peut lancer aucune action.

## Ses limites

- Windows 10 ou 11, 64 bits.
- Environ 0,8 Go de disque et 0,7 Go de mémoire pour la voix, mise en pause quand elle ne sert pas. L'écoute fine des ordres est facultative : 0,5 Go de plus sur le disque et 1,2 Go de mémoire. La discussion libre est facultative et éteinte au départ : elle demande 3 Go de plus sur le disque et 2,5 Go de mémoire libre (6 Go pour qu'elle soit plus rapide). Elle travaille sur le processeur, pas sur la carte graphique.
- Le jeu ne donne ni les munitions ni les missiles restants, et ne permet pas à Trix de tirer, de choisir un missile ou de réparer.
- L'IA est petite : elle peut mal comprendre ou se tromper sur le jeu.
- Trix en est à ses débuts : elle n'a pas encore été essayée sur beaucoup de PC. Une mise à jour du jeu peut l'empêcher de marcher.

## Tes données

- Les données brutes du jeu et ta voix restent sur ton PC. Le son du micro n'est jamais enregistré.
- Trix écrit sur ton PC, dans des fichiers texte, tes souvenirs, vos 50 derniers échanges et un journal de 1 000 lignes. Rien n'est envoyé tout seul. Tu peux les lire et les effacer dans Réglages.
- Ta phrase secrète et ta clé ElevenLabs sont gardées dans le coffre de Windows, seulement si tu les enregistres.
- Trix va sur Internet pour télécharger ses modèles une fois (Hugging Face), pour regarder à chaque démarrage si une mise à jour existe sur GitHub (elle ne s'installe que si tu cliques), pour télécharger la liste des prix sur UEX quand tu demandes un prix ou ouvres l'onglet Commerce (UEX ne reçoit ni ta question, ni ta soute, ni ta position ; comme tout site, il voit ton adresse Internet), pour les composants Visual C++ s'ils manquent (Microsoft) et, si tu choisis ElevenLabs et que tu l'acceptes, pour lui envoyer les phrases que Trix doit dire (elles peuvent contenir des infos de ta partie, comme « Bouclier droit à 38 % »), avec ta clé et la voix choisie. Les données brutes du jeu, le son de ton micro et ta phrase secrète ne lui sont jamais envoyés, ni les fichiers de ta mémoire et de ton journal.

**Aide et vie privée :** serveur Discord =SEPT=, https://discord.gg/9xQUyYUkmh

## Voix

Trix a douze voix françaises intégrées, qui parlent sans Internet ni carte graphique. Trix douce, Trix vive et Trix homme sont des voix inventées. Les neuf autres viennent de vraies personnes : Estelle et Théo de voix données au domaine public (CC0) et publiées par Kyutai, Camille, Louise, Juliette, Manon, Marc, Antoine et Julien de lectures du jeu de données CML-TTS (CC BY 4.0), transformées en voix pour Trix. Ces prénoms sont inventés, et ces personnes n'approuvent pas Trix. « Voix de Trix » propose aussi les voix de Windows, [Voicebox](https://voicebox.sh) et ElevenLabs avec ta propre clé : Trix dit alors tout avec cette voix, et reprend une voix incluse si Internet ou les crédits manquent. Le volume et le bouton muet sont sous Trix.

## Licences

Trix est gratuite et non commerciale. Elle utilise :

| Élément | Licence |
|---|---|
| SDK Star Citizen de Cloud Imperium Games, dans `sdk/` | [Star Citizen Developer Terms and Licence](sdk/LICENSE) |
| [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) de Kyutai (voix) | Programme MIT, modèle français CC BY 4.0, avec des usages interdits (voir les conditions de l'installateur) |
| Qwen3-TTS (création des trois voix de Trix) | Apache 2.0 |
| Voix [Estelle et Théo](https://huggingface.co/kyutai/tts-voices), publiées par Kyutai | CC0 |
| Sept voix tirées de [CML-TTS](https://huggingface.co/datasets/ylacombe/cml-tts), modifiées | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| Qwen3 4B (IA) | Apache 2.0 |
| Whisper, whisper.cpp, llama.cpp | MIT |
| Bibliothèques Rust | [Liste et textes](licences/) |

Les images de Trix ont été générées avec ChatGPT.

Les logos des constructeurs viennent du [Fan Kit officiel](https://robertsspaceindustries.com/en/fankit) et ne sont pas modifiés, seulement réduits pour l'affichage. **Ils sont inclus dans Trix quand tu l'installes.** Ils ne manquent que dans le code source, car ils ne sont pas couverts par ses licences : pour fabriquer ta propre version avec les logos, accepte l'accord du Fan Kit et place-les dans `ui/logos/`. Sans eux, cette version affiche les initiales du constructeur.

> This site is not endorsed by or affiliated with the Cloud Imperium or Roberts Space Industries group of companies. All game content and materials are copyright Cloud Imperium Rights LLC and Cloud Imperium Rights Ltd.. Star Citizen®, Squadron 42®, Roberts Space Industries®, and Cloud Imperium® are registered trademarks of Cloud Imperium Rights LLC. All rights reserved.
>
> Star Citizen®, Roberts Space Industries® and Cloud Imperium® are registered trademarks of Cloud Imperium Rights LLC

## Compiler

Place d'abord `protoc.exe` ([Protocol Buffers](https://github.com/protocolbuffers/protobuf/releases)) dans `tools/`.

```powershell
cargo test
cargo build --release
```

L'exécutable est créé dans `target\release\Copilot.exe` (l'installateur le nomme `Trix.exe`).

Pour créer l'installateur :

```powershell
npx @tauri-apps/cli@2 build --config installateur/tauri.installateur.json
```

Le dossier `moteurs/` n'est pas dans le dépôt. Il faut y mettre les programmes de llama.cpp (`ia`), whisper.cpp (`ecoute`) et Pocket TTS (`voix`), avec leurs licences, les réglages et les douze voix. L'installateur contient Trix et ces moteurs. Le modèle de la voix (0,7 Go) est téléchargé au premier lancement, celui de l'écoute fine (0,5 Go) et ceux de la discussion (3 Go, écoute comprise) seulement si on les allume.

## Organisation

| Dossier | Contenu |
|---|---|
| `src/view.rs` | Lecture des trames et alertes |
| `src/actions.rs` | Raccourcis affichés |
| `src/commands.rs` | Phrases comprises à l'oral et réponses |
| `src/listen.rs`, `src/speak.rs`, `src/tts.rs` | Micro, voix, voix intégrée |
| `src/motors.rs`, `src/setup.rs` | Moteurs de l'IA et de l'écoute, téléchargement au premier lancement |
| `src/brain.rs` | Discussion avec l'IA locale |
| `src/trade.rs`, `src/market.rs` | Prix des marchandises : questions et réponses, liste d'UEX et soute |
| `src/lingo.rs` | Jargon des pilotes |
| `src/memory.rs`, `src/trace.rs` | Mémoire et journaux |
| `src/update.rs` | Mise à jour depuis GitHub |
| `src/keys.rs` | Raccourci pour parler |
| `src/sim.rs` | Mode simulé |
| `src/main.rs` | Fenêtre et connexion |
| `ui/` | Interface, avec les poses de Trix |
| `sdk/` | Extrait non modifié du SDK Star Citizen 5.0.4 de CIG, sous sa licence (`sdk/LICENSE`) |
| `tools/protoc.exe` | Compilateur Protocol Buffers, utilisé seulement pour compiler |

À chaque nouvelle version du jeu, il faut remplacer `sdk/` par le SDK correspondant et recompiler.
