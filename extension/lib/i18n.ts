import { browser } from 'wxt/browser';
import { getSettings } from './settings';

type Dict = Record<string, string>;

const en: Dict = {
  appName: 'Zylra',
  actionTitle: 'Send this page to Zylra',
  tagline: 'Download the page you are looking at with the Zylra desktop app.',
  analyze: 'Analyze',
  analyzing: 'Reading the page…',
  best: 'Best quality',
  quality: 'Quality',
  audioOnly: 'Audio only',
  audioFormat: 'Audio format',
  presetAuto: 'Automatic (default quality)',
  presetBest: 'Best quality',
  preset1080: 'Up to 1080p',
  preset720: 'Up to 720p',
  audioMp3: 'Audio · MP3',
  audioFlac: 'Audio · FLAC',
  playlist: 'Playlist',
  thisVideo: 'This item',
  wholePlaylist: 'Whole playlist',
  download: 'Download with Zylra',
  started: 'Sent to Zylra',
  duplicate: 'Already in the Zylra queue',
  cancel: 'Cancel',
  reveal: 'Show in folder',
  openApp: 'Open Zylra',
  settings: 'Settings',
  online: 'Connected',
  offline: 'Zylra is not running',
  connecting: 'Connecting…',
  starting: 'Starting…',
  startingBody: 'Zylra is opening. This takes a few seconds.',
  checking: 'Checking…',
  appUnavailableTitle: 'Zylra is not running',
  appUnavailableBody: 'Open Zylra, then press “Check again”.',
  bridgeNotAnsweringTitle: 'The bridge did not answer',
  bridgeNotAnsweringBody:
    'The bridge did not answer — reinstall the bridge from Zylra (Extension → Add to browser).',
  hostForbiddenTitle: 'This extension cannot use the bridge',
  hostForbiddenBody:
    'The extension id is not in the bridge’s allowed origin list. Reinstall the bridge from Zylra.',
  hostMissingTitle: 'Zylra desktop app not found',
  hostMissingBody:
    'Open the Zylra desktop app, go to Extension, and press “Add to browser”. That installs the bridge, adds this extension and pins its icon. The extension only talks to the app on this computer.',
  installHint: 'After an app update, press “Add to browser” again, then reload this extension.',
  retry: 'Check again',
  jobs: 'Queue',
  noJobs: 'No active downloads',
  recent: 'Recently finished',
  defaultPreset: 'Default quality',
  defaultPlaylist: 'When a link is a playlist',
  notifyOnComplete: 'Notify me when a download finishes',
  language: 'Language',
  langAuto: 'Follow browser',
  langEn: 'English',
  langAr: 'العربية',
  diagnostics: 'Diagnostics',
  hostVersion: 'Host version',
  appVersion: 'App version',
  lastError: 'Last error',
  protocol: 'Protocol',
  save: 'Save',
  saved: 'Saved',
  done: 'Done',
  errorGeneric: 'Something went wrong',
  probeDegradedTitle: 'Could not read this page',
  probeDegradedBody:
    'Send it anyway: Zylra will still try the download with its default quality.',
  invalidUrl: 'This page cannot be downloaded',
  unsupported: 'Not available on this site.',
  completed: 'Download complete',
  failed: 'Download failed',
  paused: 'Paused',
  queued: 'Queued',
  downloading: 'Downloading',
  onboardingTitle: 'Connect Zylra to your browser',
  onboardingLead:
    'The extension is the remote control. Zylra does the downloading, with yt-dlp and ffmpeg, on this computer.',
  onboardingStep1:
    'Open the Zylra desktop app, go to Extension, and press “Add to browser”. It installs the bridge, adds this extension and pins its icon.',
  onboardingStep2: 'If the browser was already open, restart it once so the new policy applies.',
  onboardingStep3: 'Press “Check again” below. When the status turns green, open any video page.',
  openOptions: 'Extension settings',
  downloadApp: 'Download Zylra',
  analyzingHint: 'Analysis uses the local Zylra engine. Nothing leaves this computer.',
  selectQuality: 'Choose a format',
  autoQuality: 'Automatic (preset)',
  sizeUnknown: 'size unknown',
  duration: 'Duration',
  playlistItems: '{count} items',
  unknownExtractor: 'this site',
};

const ar: Dict = {
  appName: 'زيلرا',
  actionTitle: 'أرسل هذه الصفحة إلى زيلرا',
  tagline: 'نزّل الصفحة التي تشاهدها عبر تطبيق زيلرا المكتبي.',
  analyze: 'تحليل',
  analyzing: 'جارٍ قراءة الصفحة…',
  best: 'أفضل جودة',
  quality: 'الجودة',
  audioOnly: 'صوت فقط',
  audioFormat: 'صيغة الصوت',
  presetAuto: 'تلقائي (الجودة الافتراضية)',
  presetBest: 'أفضل جودة',
  preset1080: 'حتى 1080p',
  preset720: 'حتى 720p',
  audioMp3: 'صوت · MP3',
  audioFlac: 'صوت · FLAC',
  playlist: 'قائمة التشغيل',
  thisVideo: 'هذا العنصر',
  wholePlaylist: 'القائمة كاملة',
  download: 'التنزيل بواسطة زيلرا',
  started: 'أُرسل إلى زيلرا',
  duplicate: 'موجود مسبقاً في قائمة زيلرا',
  cancel: 'إلغاء',
  reveal: 'إظهار في المجلد',
  openApp: 'فتح زيلرا',
  settings: 'الإعدادات',
  online: 'متصل',
  offline: 'زيلرا غير مشغّل',
  connecting: 'جارٍ الاتصال…',
  starting: 'جارٍ التشغيل…',
  startingBody: 'زيلرا قيد الفتح. يستغرق ذلك بضع ثوانٍ.',
  checking: 'جارٍ التحقق…',
  appUnavailableTitle: 'زيلرا غير مشغّل',
  appUnavailableBody: 'افتح زيلرا ثم اضغط «تحقق مرة أخرى».',
  bridgeNotAnsweringTitle: 'لم يستجب الجسر',
  bridgeNotAnsweringBody:
    'لم يستجب الجسر — أعد تثبيت الجسر من زيلرا (الإضافة ← أضفها إلى المتصفح).',
  hostForbiddenTitle: 'هذه الإضافة لا تستطيع استخدام الجسر',
  hostForbiddenBody:
    'معرّف الإضافة غير موجود في قائمة الأصول المسموح بها للجسر. أعد تثبيت الجسر من زيلرا.',
  hostMissingTitle: 'لم يُعثر على تطبيق زيلرا المكتبي',
  hostMissingBody:
    'افتح تطبيق زيلرا المكتبي ثم الإضافة ← «أضفها إلى المتصفح». يثبّت ذلك الجسر ويضيف الإضافة ويثبّت أيقونتها. الإضافة تتحدث مع التطبيق على هذا الجهاز فقط.',
  installHint: 'بعد تحديث التطبيق اضغط «أضفها إلى المتصفح» مرة أخرى ثم أعد تحميل الإضافة.',
  retry: 'تحقق مرة أخرى',
  jobs: 'قائمة الانتظار',
  noJobs: 'لا توجد تنزيلات نشطة',
  recent: 'اكتمل حديثاً',
  defaultPreset: 'الجودة الافتراضية',
  defaultPlaylist: 'عندما يكون الرابط قائمة تشغيل',
  notifyOnComplete: 'أعلمني عند اكتمال التنزيل',
  language: 'اللغة',
  langAuto: 'حسب المتصفح',
  langEn: 'English',
  langAr: 'العربية',
  diagnostics: 'التشخيص',
  hostVersion: 'إصدار الجسر',
  appVersion: 'إصدار التطبيق',
  lastError: 'آخر خطأ',
  protocol: 'البروتوكول',
  save: 'حفظ',
  saved: 'تم الحفظ',
  done: 'تم',
  errorGeneric: 'حدث خطأ ما',
  probeDegradedTitle: 'تعذّرت قراءة الصفحة',
  probeDegradedBody: 'أرسلها رغم ذلك: سيحاول زيلرا التنزيل بالجودة الافتراضية.',
  invalidUrl: 'لا يمكن تنزيل هذه الصفحة',
  unsupported: 'غير متاح على هذا الموقع.',
  completed: 'اكتمل التنزيل',
  failed: 'فشل التنزيل',
  paused: 'متوقف مؤقتاً',
  queued: 'في الانتظار',
  downloading: 'جارٍ التنزيل',
  onboardingTitle: 'اربط زيلرا بمتصفحك',
  onboardingLead:
    'الإضافة هي وحدة التحكم. زيلرا هو من ينزّل باستخدام yt-dlp و ffmpeg على هذا الجهاز.',
  onboardingStep1:
    'افتح تطبيق زيلرا ثم الإضافة واضغط «أضفها إلى المتصفح». يثبّت الجسر ويضيف الإضافة ويثبّت أيقونتها.',
  onboardingStep2: 'إن كان المتصفح مفتوحاً فأعد تشغيله مرة واحدة لتُطبّق السياسة الجديدة.',
  onboardingStep3: 'اضغط «تحقق مرة أخرى» بالأسفل. عندما يصبح الحالة أخضر افتح أي صفحة فيديو.',
  openOptions: 'إعدادات الإضافة',
  downloadApp: 'نزّل زيلرا',
  analyzingHint: 'التحليل يستخدم محرك زيلرا المحلي. لا يغادر شيء هذا الجهاز.',
  selectQuality: 'اختر صيغة',
  autoQuality: 'تلقائي (حسب الإعداد)',
  sizeUnknown: 'الحجم غير معروف',
  duration: 'المدة',
  playlistItems: '{count} عنصراً',
  unknownExtractor: 'هذا الموقع',
};

const dicts: Record<string, Dict> = { en, ar };

let active: 'en' | 'ar' = 'en';

export function detectLanguage(): 'en' | 'ar' {
  const raw = (browser.i18n.getUILanguage() || navigator.language || 'en').toLowerCase();
  return raw.startsWith('ar') ? 'ar' : 'en';
}

export async function initI18n(): Promise<'en' | 'ar'> {
  const settings = await getSettings();
  active = settings.language === 'auto' ? detectLanguage() : settings.language;
  return active;
}

export function language(): 'en' | 'ar' {
  return active;
}

export function isRtl(): boolean {
  return active === 'ar';
}

export function applyDirection(root: HTMLElement = document.documentElement) {
  root.lang = active;
  root.dir = isRtl() ? 'rtl' : 'ltr';
}

export function t(key: string, vars?: Record<string, string | number>): string {
  const template = dicts[active]?.[key] ?? en[key] ?? key;
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in vars ? String(vars[name]) : match,
  );
}
