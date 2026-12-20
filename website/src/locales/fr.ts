import type { Copy } from "./en";
import type { LocaleMeta } from "./types";

export const fr: Copy = {
  navLabel: "Sections",
  skipToContent: "Aller au contenu",
  navHow: "Fonctionnement",
  navApp: "L'application",
  navExtension: "Extension",
  navQuestions: "Questions",
  navDownload: "Télécharger",

  themeLabel: "Thème",
  paletteLabel: "Palette",
  light: "Clair",
  dark: "Sombre",
  system: "Système",
  langLabel: "Langue",
  tickerLabel: "Points forts",

  heroEyebrow: "Application de bureau · Linux, Windows, macOS",
  heroBadge: "Gratuit",
  heroTitle1: "Tous les sites.",
  heroTitle2: "Un seul téléchargeur.",
  heroLead:
    "Zylra est un gestionnaire de téléchargements pour votre ordinateur. Il réunit les téléchargements de tous les sites dans une seule liste, récupère les gros fichiers en plusieurs parties à la fois et reprend là où il s'est arrêté. Sans compte, sans cloud.",
  downloadFor: "Télécharger pour",
  addToBrowser: "Ajouter au navigateur",
  heroPlatformNote:
    "Récupérez l'installateur depuis les versions publiées sur GitHub et c'est parti.",
  heroStat1: "connexions par fichier",
  heroStat2: "compte requis",
  heroStat3: "dossier sur votre ordinateur",
  heroReleaseLabel: "Dans l'application",
  heroReleaseState: "Aperçu",
  heroPlateTitle: "Une seule file d'attente.",
  heroSource: "Code source sur GitHub",
  heroLicenseNote: "MIT · utilisation libre",
  repoAria: "Ouvrir Zylra sur GitHub",
  repoStarsLabel: "Étoiles GitHub",

  folioHow: "01 · Fonctionnement",
  benefitsTitle: "Ce qu'il fait, sans argumentaire.",
  benefitsLead: "Quatre choses que vous remarquerez dès le premier gros fichier.",
  benefit1Title: "Les gros fichiers ne traînent plus.",
  benefit1Body:
    "Un fichier en lien direct se télécharge en parallèle sur seize connexions au plus : un serveur lent ne condamne plus à un après-midi perdu.",
  benefit2Title: "Une seule file d'attente pour tout.",
  benefit2Body:
    "Collez un lien, importez une liste ou déposez des liens sur la fenêtre. Ils rejoignent la même file d'attente, dans l'ordre où vous les avez ajoutés.",
  benefit3Title: "La reprise, pour de vrai.",
  benefit3Body:
    "Chaque partie d'un fichier garde sa place sur le disque. Fermez l'application en plein transfert : elle reprend au dernier octet écrit, pas à zéro.",
  benefit4Title: "Le cloud, c'est votre disque.",
  benefit4Body:
    "La liste, l'historique et les réglages vivent dans un seul dossier sur votre ordinateur. Sans compte, sans synchronisation, sans traçage.",

  folioApp: "02 · L'application",
  surfacesTitle: "Trois écrans. Rien à apprendre.",
  surfacesLead: "Le premier téléchargement fait office de tutoriel.",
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
  extTitle: "Un bouton, pas un deuxième téléchargeur.",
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
    "Il demande votre mot de passe une seule fois sous Linux et macOS. Aucun droit administrateur sous Windows.",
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
  platformLinux: "Linux",
  platformWindows: "Windows",
  platformMac: "macOS",
  platformAppImage: "Linux AppImage",
  platformDeb: "Linux deb",
  platformUnknown: "votre système",

  folioCompare: "05 · Comparaison",
  compareTitle: "Intégré au navigateur, ou conçu pour la tâche.",
  compareLead:
    "Un navigateur enregistre un lien. Zylra est pensé autour du fichier, après le clic.",
  compareFeature: "Ce que vous obtenez",
  compareBrowser: "Téléchargeur du navigateur",
  compareZylra: "Zylra",
  folioFaq: "06 · Questions",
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
  footerOpenSource: "Gratuit et open source",
  footerRights: "Conçu pour Linux, Windows et macOS.",
};

export const frTicker: string[] = [
  "Tous les sites dans une seule file d'attente",
  "Jusqu'à 16 parties par fichier",
  "Reprend là où il s'est arrêté",
  "Sans compte, sans cloud",
  "Pour Linux, Windows et macOS",
  "Extension pour Chrome et Firefox",
  "Gratuit et open source",
];

export const frCompare: Array<[string, string, string]> = [
  ["Reprise après redémarrage", "Parfois", "Depuis le dernier octet"],
  ["Connexions par fichier", "Une", "Jusqu'à seize"],
  ["Une file d'attente pour tout", "Non", "Oui"],
  ["Récupère la vidéo d'une page", "Lien uniquement", "Trouve le média"],
  ["Coller une liste de liens", "Non", "Oui"],
  ["Code source", "Fermé", "MIT"],
];

export const frMeta: LocaleMeta = {
  title:
    "Zylra — Gestionnaire de téléchargements rapide et privé pour Windows, Linux et macOS",
  description:
    "Gestionnaire de téléchargements libre et gratuit pour Windows, Linux et macOS : jusqu'à 16 connexions par fichier, reprise après redémarrage, téléchargement de vidéos via yt-dlp et extension Chrome et Firefox. Sans compte, sans télémétrie.",
  ogAlt:
    "Zylra — un gestionnaire de téléchargements rapide et privé pour Windows, Linux et macOS",
  ogLocale: "fr_FR",
  keywords:
    "Zylra, gestionnaire de téléchargements, accélérateur de téléchargement, interface graphique yt-dlp, téléchargeur vidéo, extension Chrome, extension Firefox, gestionnaire de téléchargements Windows, gestionnaire de téléchargements Linux, gestionnaire de téléchargements macOS, open source",
};
