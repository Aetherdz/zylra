import type { Copy } from "./en";
import type { HelpCopy, LocaleMeta } from "./types";

export const fr: Copy = {
  navLabel: "Sections",
  skipToContent: "Aller au contenu",
  navHow: "Fonctionnement",
  navApp: "L'application",
  navExtension: "Extension",
  navQuestions: "Questions",
  navDownload: "Télécharger",
  navCli: "CLI",
  navBench: "Mesures",
  menuOpen: "Ouvrir le menu",
  menuClose: "Fermer le menu",

  themeLabel: "Thème",
  light: "Clair",
  dark: "Sombre",
  system: "Système",
  langLabel: "Langue",
  tickerLabel: "Points forts",

  heroEyebrow: "Rapide · Sécurisé · Léger",
  heroBadge: "Open source",
  heroTitle1: "Téléchargements rapides.",
  heroTitle2: "Gardez-les sur votre disque.",
  heroLead: "Zylra est un gestionnaire de téléchargements pour votre ordinateur. Il réunit les téléchargements directs dans une seule file, récupère les gros fichiers sur jusqu'à trente-deux connexions et reprend là où il s'est arrêté. Sans compte, sans cloud.",
  downloadFor: "Télécharger pour",
  addToBrowser: "Ajouter au navigateur",
  heroSource: "Code source sur GitHub",
  heroLicenseNote: "Licence MIT",
  heroAppAlt: "L'application Zylra et sa file de téléchargement",
  heroFeature1Title: "Ultra rapide",
  heroFeature1Body: "Moteur multithread",
  heroFeature2Title: "Sécurisé",
  heroFeature2Body: "Vos données restent les vôtres",
  heroFeature3Title: "Extensible",
  heroFeature3Body: "Composez votre flux de travail",
  repoAria: "Ouvrir Zylra sur GitHub",
  repoStarsLabel: "Étoiles GitHub",

  folioHow: "01 · Fonctionnement",  benefitsTitle: "Ce qui change sur un gros fichier.",
  benefitsLead: "Quatre choses visibles dès le premier gros téléchargement.",
  benefit1Title: "Les gros fichiers ne traînent plus.",
  benefit1Body:
    "Un fichier en lien direct se télécharge en parallèle sur trente-deux connexions au plus : un serveur lent ne condamne plus à un après-midi perdu.",
  benefit2Title: "Une seule file d'attente pour tout.",
  benefit2Body:
    "Collez un lien, importez une liste ou déposez des liens sur la fenêtre. Ils rejoignent la même file d'attente, dans l'ordre où vous les avez ajoutés.",
  benefit3Title: "La reprise, pour de vrai.",
  benefit3Body:
    "Chaque partie d'un fichier garde sa place sur le disque. Fermez l'application en plein transfert : elle reprend au dernier octet écrit, pas à zéro.",
  benefit4Title: "Tout reste dans un dossier local.",
  benefit4Body: "La file, l'historique et les réglages vivent dans un seul dossier sur votre ordinateur. Sans compte, sans synchronisation, sans traçage.",

  folioApp: "02 · L'application",
  surfacesTitle: "Trois vues d'une même file.",
  surfacesTitleAccent: "une même file.",
  surfacesLead: "La file d'attente, le bouton du navigateur et l'historique.",
  surface1Title: "Fig. 1 — La file d'attente",
  surface1Body:
    "Tous les téléchargements dans une seule liste, dans l'ordre. Chaque ligne affiche le nom, la destination, la progression et la vitesse. Les lignes terminées restent en place, avec les actions ouvrir, afficher dans le dossier et lire.",
  surface2Title: "Fig. 2 — Le bouton du navigateur",
  surface2Body:
    "Sur une page contenant un fichier ou une vidéo, appuyez sur Zylra. La fenêtre de l'extension affiche ce que propose la page et attend votre choix. Elle ne lance jamais de téléchargement d'elle-même.",
  surface3Title: "Fig. 3 — L'historique",
  surface3Body:
    "Chaque téléchargement terminé reste dans une liste locale unique. Recherchez-y par titre, lien ou dossier, puis ouvrez le fichier, affichez-le dans son dossier, copiez son lien ou lisez une vidéo dans le lecteur intégré. Effacez l'historique quand vous voulez : rien ne quitte cet ordinateur.",
  surfaceLiveLink: "Ouvrir la vraie interface dans votre navigateur",

  folioExtension: "03 · Extension",
  extTitle: "L'extension transmet le lien, rien de plus.",
  extLead:
    "L'extension trouve le lien et le confie à Zylra sur votre ordinateur. Elle ne télécharge jamais rien elle-même.",
  matrixBrowser: "Navigateur",
  matrixBuild: "Version",
  matrixDownload: "Téléchargement",
  matrixChromium: "Chromium",
  matrixChromiumBrowsers: "Chrome, Edge, Brave, Opera, Vivaldi",
  matrixFirefox: "Firefox",
  matrixFirefoxBuild: "Firefox",
  matrixSafari: "Safari",
  matrixSafariNote: "Non pris en charge. L'application de bureau fonctionne toujours sur macOS.",
  matrixNone: "—",
  extChromeZip: "Zip Chromium",
  extFirefoxZip: "Zip Firefox",
  extMatrixNote:
    "Opera utilise toujours le zip. Firefox ne garde un module complémentaire temporaire que jusqu'à la fermeture du navigateur.",
  extStep1Title: "Installez d'abord l'application de bureau.",
  extStep1Body:
    "L'extension n'a personne à qui parler tant que Zylra n'est pas installé. Prenez ci-dessus le paquet correspondant à votre système, puis revenez.",
  extStep2Title: "Téléchargez le zip pour votre navigateur.",
  extStep2Body:
    "Le zip Chromium couvre Chrome, Edge, Brave, Opera et Vivaldi. Firefox a son propre fichier. Les deux sont hébergés ici : ni magasin d'extensions, ni file de validation.",
  extStep3Title: "Chargez-la dans un navigateur Chromium.",
  extStep3Body:
    "Décompressez l'archive. Ouvrez la page des extensions de votre navigateur, activez le mode développeur, choisissez « Charger l'extension non empaquetée » et sélectionnez le dossier.",
  extStep4Title: "Chargez-la dans Firefox.",
  extStep4Body:
    "Décompressez l'archive. Ouvrez la page de débogage, choisissez « Charger un module complémentaire temporaire » et sélectionnez manifest.json dans le dossier. Firefox le conserve jusqu'à la fermeture du navigateur : rechargez-le après un redémarrage.",
  extManagedTitle: "Plusieurs machines.",
  extManagedLead:
    "Un petit script installe l'application, enregistre l'extension et l'approuve : personne n'a besoin de la charger à la main.",
  extManagedNote:
    "Demande une confirmation unique : votre mot de passe sous Linux et macOS, l’accord Administrateur sous Windows. Sur un PC Windows non géré, Zylra prépare aussi le dossier pour un « Charger l’extension non empaquetée » unique.",
  extWindowsHelp: "Windows affiche « Non écrite » ? Lire le correctif",
  extPreviewAlt:
    "La fenêtre de l'extension Zylra dans un navigateur : la vidéo trouvée, les choix de qualité et de piste audio, et la file de téléchargements en dessous.",
  commandLabel: "Script d'installation",
  extCopy: "Copier",
  extCopied: "Copié",

  folioDownload: "04 · Téléchargement",
  dlTitleA: "Téléchargez",
  dlTitleB: "Zylra",
  dlLead:
    "Les installateurs des trois systèmes viennent de la même source. Si la page a mal identifié votre système, choisissez un paquet ci-dessous.",
  dlAll: "Toutes les versions",
  dlNote:
    "Chaque installateur est compilé à partir de la même source publique, et chaque version est gratuite.",
  dlScriptLabel: "Installer avec un script",
  dlScriptTitle: "Installez en une commande.",
  dlScriptNote:
    "Le script récupère la dernière version pour votre système, l’installe dans votre dossier utilisateur et crée un lanceur. Vous préférez un paquet ? Utilisez les boutons ci-dessus.",
  dlPackagesLabel: "Gestionnaires de paquets",
  dlPackagesTitle: "Vous préférez un gestionnaire de paquets ?",
  dlPackagesNote:
    "Installez et mettez à jour Zylra avec winget sous Windows, Homebrew sous macOS ou l’AUR sous Arch Linux. Tous les manifestes sont dans le dépôt, sous packaging/.",
  platformArch: "Arch Linux",
  platformLinux: "Linux",
  platformWindows: "Windows",
  platformMac: "macOS",
  platformAppImage: "Linux AppImage",
  platformDeb: "Linux deb",
  platformUnknown: "votre système",

  folioCli: "05 · Ligne de commande",
  cliTitle: "La même file d'attente, depuis votre terminal.",
  cliLead:
    "zylra-cli est un petit client en ligne de commande pour l'application de bureau Zylra. Il parle à l'application en cours d'exécution via le même pont local que l'extension de navigateur — sans compte, sans second téléchargeur.",
  cliInstallLabel: "Installer zylra-cli",
  cliPlatformUnix: "Linux / macOS",
  cliCopy: "Copier",
  cliCopied: "Copié",
  cliNote:
    "S'installe séparément de l'application de bureau dans ~/.zylra/bin et l'ajoute au PATH. L'application doit être ouverte, ou passez --launch pour que la CLI la démarre.",
  cliExamplesTitle: "Essayez",
  cliEx1Hint: "Mettre un lien en file d'attente",
  cliEx2Hint: "Afficher la file d'attente",
  cliEx3Hint: "Sortie JSON exploitable par une machine",
  cliEx4Hint: "Démarrer l'application si elle est fermée, puis mettre un lien en file d'attente",
  cliEx5Hint: "Inspecter un téléchargement par son id",
  cliDocsLink: "Documentation de la CLI",
  cliPreviewAlt:
    "L'écran interactif de zylra-cli dans un terminal : le logo Zylra, la version 0.9.3, l'extension connectée et trois téléchargements avec barres de progression.",

  folioPerf: "06 · Mesures",
  perfTitle: "Mesuré, puis écrit.",
  perfLead:
    "Des exécutions réelles sur la version 0.7.0. Chaque chiffre renvoie à son fichier de preuve, réserves comprises.",
  perfMemoryTitle: "Mémoire : Zylra 0.7.0 face à Prism 1.4.3",
  perfMemoryLead:
    "Taille proportionnelle médiane (PSS), en MiB — plus bas, mieux. Même VM Linux, rendu logiciel.",
  perfIdle: "Inactif, fenêtre ouverte",
  perfHidden: "Réduit dans la barre système",
  perfDownloads: "Trois téléchargements actifs",
  perfMemoryNote:
    "Zylra 0.7.0 : une exécution, 20 échantillons PSS. Prism 1.4.3 : médiane de trois exécutions de la référence Phase 0. 61 % de la mémoire inactive de Zylra revient aux processus de rendu et réseau de WebKitGTK.",
  perfSweepTitle: "Fragments média : 4 → 8 → 16 connexions",
  perfSweepLead:
    "Fichier HLS de 40 s, 40 segments, plafond de 300 Ko/s par connexion. Médiane de trois exécutions ; plus la barre est haute, plus le débit est élevé.",
  perfConn: "conn.",
  perfSweepNote:
    "16 connexions ont terminé le même fichier en 2,06 s au lieu de 6,30 s avec 4 (3,1× plus vite). Fichier en loopback : le plafond de 300 Ko/s est la seule limite.",
  perfDeltaTitle: "Mémoire 0.6.3 → 0.7.0, les six scénarios",
  perfHistory: "10 000 lignes d’historique",
  perfYtdlp: "Tâche yt-dlp",
  perf7z: "Archive 7z, 256 MiB",
  perfEvidence: "Preuves",
  perfCaveat:
    "Une seule VM Linux (Ubuntu 24.04, 2 vCPU, 7,8 Gio, sans swap), Xvfb 1920×1080 + openbox, rendu logiciel `WEBKIT_DISABLE_DMABUF_RENDERER=1`, WebKitGTK 2.52.6. Zylra 0.7.0 : une exécution, 20 relevés PSS ; Prism : trois exécutions qui s’écartent de ±~60 Mio sur cette VM partagée. Historique : 10 000 lignes mesurent 216,69 Mio contre 218,44 Mio à vide (−1,75 Mio, dans le bruit). Windows et macOS n’ont pas été mesurés.",

  folioCompare: "07 · Comparaison",
  compareTitle: "Ce qui distingue Zylra du navigateur.",
  compareLead: "Le navigateur enregistre le lien. Zylra est pensé autour de ce qui arrive au fichier ensuite.",
  compareFeature: "Ce que vous obtenez",
  compareBrowser: "Téléchargeur du navigateur",
  compareZylra: "Zylra",
  folioFaq: "08 · Questions",
  faqTitle: "Des questions, des réponses claires.",
  faqLead: "Si la vôtre manque, ouvrez une issue sur GitHub.",
  faq1Q: "Combien coûte Zylra ?",
  faq1A:
    "Rien. Il est open source sous licence MIT, sans compte, sans version d'essai et sans offre payante.",
  faq2Q: "Où vont mes liens et mes téléchargements ?",
  faq2A:
    "Ils restent sur votre ordinateur. Les fichiers passent directement du site à votre disque, et la file d'attente, l'historique et les réglages vivent dans un seul dossier local. Aucune synchronisation, aucune statistique d'usage.",
  faq3Q: "Puis-je fermer l'application pendant un téléchargement ?",
  faq3A:
    "Oui. Chaque partie du fichier garde sa place sur le disque, et le prochain lancement reprend là où il s'est arrêté.",
  faq4Q: "Que puis-je télécharger ?",
  faq4A:
    "Tout fichier dont vous avez le lien, quelle que soit sa taille. Sur les pages vidéo, choisissez la qualité souhaitée et enregistrez l'audio, les listes de lecture ou les sous-titres lorsqu'ils sont proposés.",
  faq5Q: "Quels systèmes sont pris en charge ?",
  faq5A:
    "Linux en .deb et AppImage, Windows avec un installateur, macOS avec un DMG. Les trois sont compilés à partir de la même source.",
  faq6Q: "Ai-je besoin de l'extension de navigateur ?",
  faq6A:
    "Non. Collez un lien dans l'application et elle le télécharge. L'extension vous épargne le copier-coller et vous laisse choisir parmi ce que propose la page.",
  faq7Q: "Comment installer l'extension sans passer par un magasin ?",
  faq7A:
    "Téléchargez le zip pour votre navigateur, décompressez-le, puis chargez le dossier depuis la page des extensions du navigateur. Les navigateurs Chromium utilisent la version Chromium ; Firefox a la sienne.",
  faq8Q: "Est-elle compatible avec Safari ?",
  faq8A:
    "Non. L'extension est conçue pour Chromium et Firefox. L'application de bureau fonctionne toujours sur macOS : vous pouvez y coller un lien.",
  footerTagline:
    "Un gestionnaire de téléchargements qui fonctionne sur votre ordinateur. Disponible en six langues.",
  footerProduct: "Produit",
  footerResources: "Ressources",
  footerInstall: "Installation",
  footerDocs: "Documentation",
  footerReleases: "Versions",
  footerLicenseLink: "Licence",
  footerIssues: "Issues",
  footerHelp: "Aide d’installation Windows",
  footerOpenSource: "Gratuit et open source",
  footerRights: "Les contributeurs de Zylra",
};

export const frTicker: string[] = [
  "Tous les sites dans une seule file d'attente",
  "Jusqu'à 32 parties par fichier",
  "Reprend là où il s'est arrêté",
  "Sans compte, sans cloud",
  "Pour Linux, Windows et macOS",
  "Extension pour Chrome et Firefox",
  "Gratuit et open source",
];

export const frCompare: Array<[string, string, string]> = [
  ["Reprise après redémarrage", "Parfois", "Depuis le dernier octet"],
  ["Connexions par fichier", "Une", "Jusqu'à trente-deux"],
  ["Une file d'attente pour tout", "Non", "Oui"],
  ["Récupère la vidéo d'une page", "Lien uniquement", "Trouve le média"],
  ["Coller une liste de liens", "Non", "Oui"],
    ["Code source", "Fourni avec le navigateur", "MIT"],
  ];

export const frMeta: LocaleMeta = {
  title:
    "Zylra — Gestionnaire de téléchargements rapide et privé pour Windows, Linux et macOS",
  description:
    "Gestionnaire de téléchargements libre et gratuit pour Windows, Linux et macOS : jusqu'à 32 connexions par fichier, reprise après redémarrage, téléchargement de vidéos via yt-dlp et extension Chrome et Firefox. Sans compte, sans télémétrie.",
  ogAlt:
    "Zylra — un gestionnaire de téléchargements rapide et privé pour Windows, Linux et macOS",
  ogLocale: "fr_FR",
  keywords:
    "Zylra, gestionnaire de téléchargements, accélérateur de téléchargement, interface graphique yt-dlp, téléchargeur vidéo, extension Chrome, extension Firefox, gestionnaire de téléchargements Windows, gestionnaire de téléchargements Linux, gestionnaire de téléchargements macOS, open source",
};
export const frHelp: HelpCopy = {
  crumbHome: "Accueil",
  crumbExtension: "Extension",
  crumbHelp: "Aide d’installation Windows",
  eyebrow: "Windows · Installation de l’extension",
  title: "« Non écrite » sous Windows ? La cause de l’erreur d’extension et le correctif",
  lead: "Sous Windows, Zylra 0.6.0 s’arrêtait sur « Non écrite » en essayant d’ajouter l’extension à Brave, Chrome ou Edge. Zylra 0.6.1 écrit la stratégie là où Windows l’autorise et, sur un PC personnel, prépare le dossier pour un « Charger l’extension non empaquetée » unique.",
  updated: "S’applique à Zylra 0.6.1 et plus · Extension 1.0.6",
  shotAlt:
    "La carte d’installation navigateur de Zylra 0.6.0 sous Windows : Brave, Non écrite, le chemin de registre sous HKCU et le message impossible d’écrire la clé de registre.",
  shotCaption: "La carte signalée sous Windows avec Brave dans Zylra 0.6.0.",
  shotBadge: "Signalé · 0.6.0",
  whyTitle: "Pourquoi la carte affichait « Non écrite »",
  whyLead:
    "Deux règles Windows distinctes faisaient obstacle. La 0.6.0 a buté sur la première ; la seconde s’applique encore à chaque PC non géré.",
  reason1Title: "Software\\Policies est protégé",
  reason1Body:
    "Zylra 0.6.0 a tenté d’écrire la stratégie d’extension sous HKCU\\Software\\Policies sans élévation. Windows ne laisse qu’aux Administrateurs et à SYSTEM l’écriture sous Software\\Policies, dans HKCU comme dans HKLM. L’écriture a été refusée et la carte a affiché l’erreur de registre générique au lieu de la vraie cause.",
  reason2Title: "Les PC personnels ignorent l’installation forcée hors boutique",
  reason2Body:
    "Chrome, Edge et Brave n’appliquent une stratégie d’installation forcée pour une extension hors boutique que sur les appareils gérés : joints à Active Directory ou Azure AD, gérés par MDM ou inscrits à Chrome Enterprise Core. Sur un PC familial ordinaire, la stratégie est lue puis ignorée : l’extension ne s’installe pas d’elle-même.",
  fixTitle: "Ce que fait Zylra 0.6.1 à la place",
  fixLead:
    "L’écriture de la stratégie demande une fois l’accord de l’Administrateur et relit chaque valeur écrite. Si le navigateur ne charge toujours pas l’extension, l’application prépare la version Chromium publiée pour un chargement manuel qui ne demande aucun droit supplémentaire.",
  step1Title: "Mettez l’application à jour",
  step1Body:
    "Installez Zylra 0.6.1 ou une version plus récente depuis la section de téléchargement. L’extension reste en 1.0.6 ; seule l’application de bureau a changé.",
  step2Title: "Enregistrez d’abord le pont",
  step2Body:
    "Ouvrez Extension dans Zylra et appuyez sur Installer le pont. Il copie zylra-host.exe dans votre dossier utilisateur et enregistre la messagerie native pour chaque navigateur trouvé. Cette étape ne demande jamais de droits administrateur.",
  step3Title: "Ajouter au navigateur, puis accepter l’UAC une fois",
  step3Body:
    "Choisissez le navigateur et appuyez sur Ajouter au navigateur. Windows affiche une demande d’accord Administrateur. Zylra importe la stratégie dans HKLM\\Software\\Policies\\<browser>\\ExtensionSettings et relit les trois valeurs pour prouver qu’elles sont en place. Annuler la demande indique désormais cet abandon au lieu d’une erreur générique.",
  step4Title: "PC géré : redémarrez le navigateur",
  step4Body:
    "La stratégie installe et épingle l’extension au prochain démarrage du navigateur. La carte passe à Installée · v1.0.6 dès que le profil sur disque confirme sa présence.",
  step5Title: "PC personnel : un seul « Charger l’extension non empaquetée »",
  step5Body:
    "Si l’extension n’apparaît pas après quelques secondes, Zylra décompresse sa version Chromium intégrée dans %APPDATA%\\app.zylra.desktop\\extension-unpacked et ouvre la page des extensions du navigateur. Activez le mode Développeur, cliquez sur Charger l’extension non empaquetée (Load unpacked) et choisissez le dossier indiqué sur la carte ; Copier le chemin et Afficher dans le dossier sont juste à côté. La copie reste chargée après les redémarrages.",
  afterLabel: "Après la mise à jour",
  afterNote:
    "Après la mise à jour : la stratégie est vérifiée et le dossier de chargement manuel est prêt quand le navigateur en a besoin.",
  cardTitle: "Installation navigateur",
  cardBrowser: "Brave",
  cardStatus: "Stratégie écrite, pas encore prise en compte",
  cardButton: "Ouvrir Brave",
  cardElevated: "Une approbation administrateur a été demandée une fois pour la stratégie système.",
  cardUnpackedTitle: "Charger l’extension fournie manuellement",
  cardUnpackedHint: "Mode Développeur → Charger l’extension non empaquetée → choisissez ce dossier :",
  stillTitle: "Si la carte signale encore une erreur",
  still1:
    "Acceptez la demande UAC. Si vous l’avez annulée, la carte le dit maintenant ; appuyez de nouveau sur Ajouter au navigateur.",
  still2:
    "Une suite de sécurité ou une stratégie de groupe peut bloquer reg.exe ou la clé de stratégie. Autorisez l’import de registre élevé, ou mettez HKLM\\Software\\Policies\\...\\ExtensionSettings en liste blanche, puis réessayez.",
  still3:
    "Sur un parc géré, ou depuis PowerShell en mode administrateur, le script publié écrit la même stratégie et ouvre le navigateur :",
  scriptLabel: "Script d’installation Windows (PowerShell administrateur)",
  docsLink: "Notes complètes d’installation Windows",
  ctaDownload: "Télécharger Zylra",
  ctaExtension: "Retour à l’installation de l’extension",
};

export const frHelpMeta: LocaleMeta = {
  title: "Zylra sous Windows : corriger l’erreur d’extension « Non écrite »",
  description:
    "Pourquoi Zylra 0.6.0 affichait « impossible d’écrire la clé de registre » sous Windows, et comment Zylra 0.6.1 et plus écrit la stratégie du navigateur et prépare un chargement manuel unique.",
  ogAlt: "Zylra — erreur d’installation de l’extension sous Windows et correctif",
  ogLocale: "fr_FR",
  keywords:
    "Zylra Windows extension, non écrite, impossible d’écrire la clé de registre, installation extension, charger l’extension non empaquetée, stratégie Chrome, stratégie Edge, stratégie Brave, HKLM Software Policies, Zylra 0.6.1",
};
