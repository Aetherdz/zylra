import { browser } from 'wxt/browser';
import { shortError } from './format';
import { getSettings, type ExtensionLanguage } from './settings';
import { ru } from './locales/ru';
import { zhCN } from './locales/zh-CN';
import { fr } from './locales/fr';
import { hi } from './locales/hi';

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
  audioAuto: 'Auto (best audio)',
  audioTrack: 'Audio track',
  probingFormats: 'Reading available formats…',
  presetAuto: 'Auto (default)',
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
  langRu: 'Русский',
  langZhCn: '简体中文',
  langFr: 'Français',
  langHi: 'हिन्दी',
  diagnostics: 'Diagnostics',
  hostVersion: 'Host version',
  appVersion: 'App version',
  lastError: 'Last error',
  notInstalled: 'Not installed',
  notRunning: 'Not running',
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
  extracting: 'Extracting…',
  onboardingTitle: 'Connect Zylra to your browser',
  onboardingLead:
    'The extension is the remote control. Zylra does the downloading, with yt-dlp and ffmpeg, on this computer.',
  onboardingStep1:
    'Open the Zylra desktop app, go to Extension, and press “Add to browser”. It installs the bridge, adds this extension and pins its icon.',
  onboardingStep2: 'If the browser was already open, restart it once so the new policy applies.',
  onboardingStep3: 'Press “Check again” below. When the status turns green, open any video page.',
  onboardingFoot: 'This extension talks only to the Zylra app on this computer.',
  openOptions: 'Extension settings',
  downloadApp: 'Download Zylra',
  analyzingHint: 'Analysis uses the local Zylra engine. Nothing leaves this computer.',
  selectQuality: 'Choose a format',
  autoQuality: 'Automatic (preset)',
  sizeUnknown: 'size unknown',
  duration: 'Duration',
  playlistItems: '{count} items',
  unknownExtractor: 'this site',
  captureSection: 'Browser capture',
  captureEnabled: 'Capture browser downloads',
  captureEnabledHint:
    'Asks for “downloads”, “cookies” and website access permissions when enabled. Zylra only replaces a download after accepting it; otherwise the browser download continues normally.',
  capturePaused: 'Pause browser capture',
  capturePausedHint:
    'Temporarily let browser downloads run without Zylra. Captures resume when you unpause.',
  captureMinSize: 'Minimum file size (MB)',
  captureMinSizeHint:
    'Skip browser downloads smaller than this size. Set 0 to disable the size limit.',
  captureExclusions: 'Excluded sites',
  captureExclusionsHint:
    'One pattern per line: hostnames, wildcard domains, URL prefixes, or file types such as example.com, *.example.org/private or *.iso.',
  captureExclusionsPlaceholder: 'example.com\n*.example.org/private\n*.iso',
  capturePermissionDenied: 'Permissions were not granted. Browser capture stays off.',
  capturePermissionMissing:
    'Capture is enabled, but some permissions are missing. Turn it off and on again to grant them.',
  captureToggleOn: 'Browser capture is on — click to pause',
  captureTogglePaused: 'Browser capture is paused — click to resume',
  captureToggleOff: 'Browser capture is off — click to configure',
  captureAuthTitle: 'Zylra could not capture this download',
  captureAuthBody:
    'This link returned a webpage or requires signing in. Sign in to the site and try again, or let the browser download it normally.',
  'error.backend.unavailable':
    'The Zylra backend is not available. Open the desktop app and try again.',
  'error.tool.ytdlp_missing': 'yt-dlp is missing. Install it in Zylra under Settings → Media tools.',
  'error.tool.ffmpeg_missing':
    'ffmpeg is missing. It is required for audio and muting. Install it in Zylra under Settings → Media tools.',
  'error.tool.spawn_failed': 'A helper tool could not start. Check that it is installed and try again.',
  'error.disk.full': 'There is not enough disk space to finish this download.',
  'error.download.postprocess_failed':
    'The download finished, but ffmpeg could not process the file.',
  'error.extractor.failed':
    'This site did not provide a downloadable video. Check the link or try another page.',
  'error.network.failed': 'The connection failed. Check your network or proxy, then try again.',
  'error.download.failed': 'The download failed. Try again.',
  'error.url.too_many': 'Too many links in one batch. Add up to 200 at a time.',
  'error.queue.duplicate': 'This link is already in the queue.',
  'error.download.not_pausable': 'Only queued or active downloads can be paused.',
  'error.download.not_resumable': 'This download cannot be resumed. Start it again.',
  'error.download.not_retryable': 'Only failed or canceled downloads can be retried.',
  'error.download.not_restartable':
    'Only failed, canceled or paused downloads can be restarted from zero.',
  'error.download.range_rejected':
    'The server rejected the download range (HTTP 416). Restart from zero to fetch the file again.',
  'error.download.not_found': 'This download is no longer in the queue.',
  'error.setting.download_dir': 'Choose an absolute download folder that exists or can be created.',
  'error.setting.proxy': 'The proxy URL is not valid. Use http, https, socks4, socks4a, socks5 or socks5h.',
  'error.setting.template': 'The filename template is empty or not valid.',
  'error.setting.video':
    'That video codec and container cannot be combined. Choose H.264 with MP4 or MKV, or WebM with VP9/AV1.',
  'error.archive.failed': 'Packaging failed. Check the archive name, format and password.',
  'error.url.invalid': 'Enter a valid http:// or https:// link.',
  'error.setting.invalid': 'One of the settings is not valid. Check the selected options and try again.',
  'error.error.generic': 'Something went wrong. Check the details and try again.',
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
  audioAuto: 'تلقائي (أفضل صوت)',
  audioTrack: 'المسار الصوتي',
  probingFormats: 'جارٍ قراءة الصيغ المتاحة…',
  presetAuto: 'تلقائي (افتراضي)',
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
  langRu: 'الروسية',
  langZhCn: 'الصينية المبسّطة',
  langFr: 'الفرنسية',
  langHi: 'الهندية',
  diagnostics: 'التشخيص',
  hostVersion: 'إصدار الجسر',
  appVersion: 'إصدار التطبيق',
  lastError: 'آخر خطأ',
  notInstalled: 'غير مثبّت',
  notRunning: 'غير مشغّل',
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
  extracting: 'جارٍ الاستخراج…',
  onboardingTitle: 'اربط زيلرا بمتصفحك',
  onboardingLead:
    'الإضافة هي وحدة التحكم. زيلرا هو من ينزّل باستخدام yt-dlp و ffmpeg على هذا الجهاز.',
  onboardingStep1:
    'افتح تطبيق زيلرا ثم الإضافة واضغط «أضفها إلى المتصفح». يثبّت الجسر ويضيف الإضافة ويثبّت أيقونتها.',
  onboardingStep2: 'إن كان المتصفح مفتوحاً فأعد تشغيله مرة واحدة لتُطبّق السياسة الجديدة.',
  onboardingStep3: 'اضغط «تحقق مرة أخرى» بالأسفل. عندما يصبح الحالة أخضر افتح أي صفحة فيديو.',
  onboardingFoot: 'هذه الإضافة تتحدث فقط مع تطبيق زيلرا على هذا الجهاز.',
  openOptions: 'إعدادات الإضافة',
  downloadApp: 'نزّل زيلرا',
  analyzingHint: 'التحليل يستخدم محرك زيلرا المحلي. لا يغادر شيء هذا الجهاز.',
  selectQuality: 'اختر صيغة',
  autoQuality: 'تلقائي (حسب الإعداد)',
  sizeUnknown: 'الحجم غير معروف',
  duration: 'المدة',
  playlistItems: '{count} عنصراً',
  unknownExtractor: 'هذا الموقع',
  captureSection: 'التقاط تنزيلات المتصفح',
  captureEnabled: 'التقاط تنزيلات المتصفح',
  captureEnabledHint:
    'يطلب أذونات «التنزيلات» و«ملفات تعريف الارتباط» والوصول إلى المواقع عند التفعيل. لا يستبدل زيلرا التنزيل إلا بعد قبوله؛ وإلا يكمل المتصفح التنزيل بشكل طبيعي.',
  capturePaused: 'إيقاف الالتقاط مؤقتاً',
  capturePausedHint:
    'يسمح مؤقتاً بتنزيلات المتصفح دون زيلرا. يُستأنف الالتقاط عند إلغاء الإيقاف المؤقت.',
  captureMinSize: 'الحد الأدنى لحجم الملف (ميغابايت)',
  captureMinSizeHint:
    'تجاهل تنزيلات المتصفح الأصغر من هذا الحجم. اضبط القيمة على 0 لتعطيل حد الحجم.',
  captureExclusions: 'المواقع المستثناة',
  captureExclusionsHint:
    'نمط واحد في كل سطر: أسماء نطاقات أو نطاقات مع أحرف بديلة أو بادئات روابط أو أنواع ملفات، مثل example.com أو *.example.org/private أو *.iso.',
  captureExclusionsPlaceholder: 'example.com\n*.example.org/private\n*.iso',
  capturePermissionDenied: 'لم تُمنح الأذونات. يبقى التقاط المتصفح متوقفاً.',
  capturePermissionMissing:
    'الالتقاط مُفعّل لكن بعض الأذونات مفقودة. أوقفه ثم فعّله مجدداً لمنحها.',
  captureToggleOn: 'التقاط المتصفح مُفعّل — اضغط للإيقاف المؤقت',
  captureTogglePaused: 'التقاط المتصفح متوقف مؤقتاً — اضغط للاستئناف',
  captureToggleOff: 'التقاط المتصفح متوقف — اضغط للإعداد',
  captureAuthTitle: 'لم يتمكن زيلرا من التقاط هذا التنزيل',
  captureAuthBody:
    'أعاد هذا الرابط صفحة ويب أو يتطلب تسجيل الدخول. سجّل الدخول إلى الموقع ثم حاول مجدداً، أو دع المتصفح ينزّله بشكل طبيعي.',
  'error.backend.unavailable': 'خلفية زيلرا غير متاحة. افتح التطبيق المكتبي وحاول مرة أخرى.',
  'error.tool.ytdlp_missing': 'أداة yt-dlp غير مثبتة. ثبّتها من زيلرا عبر الإعدادات ← أدوات الوسائط.',
  'error.tool.ffmpeg_missing':
    'أداة ffmpeg غير مثبتة. تلزم لاستخراج الصوت وكتمه. ثبّتها من زيلرا عبر الإعدادات ← أدوات الوسائط.',
  'error.tool.spawn_failed': 'تعذّر تشغيل أداة مساعدة. تأكد من تثبيتها وحاول مرة أخرى.',
  'error.disk.full': 'لا توجد مساحة كافية على القرص لإكمال هذا التنزيل.',
  'error.download.postprocess_failed': 'اكتمل التنزيل لكن ffmpeg لم يتمكن من معالجة الملف.',
  'error.extractor.failed':
    'لم يوفّر هذا الموقع فيديو قابلًا للتنزيل. تحقق من الرابط أو جرّب صفحة أخرى.',
  'error.network.failed': 'فشل الاتصال. تحقق من الشبكة أو الوسيط ثم حاول مرة أخرى.',
  'error.download.failed': 'فشل التنزيل. حاول مرة أخرى.',
  'error.url.too_many': 'روابط كثيرة في دفعة واحدة. أضف حتى 200 رابط في المرة.',
  'error.queue.duplicate': 'هذا الرابط موجود مسبقًا في قائمة الانتظار.',
  'error.download.not_pausable': 'يمكن إيقاف التنزيلات التي في الانتظار أو الجارية فقط.',
  'error.download.not_resumable': 'لا يمكن استئناف هذا التنزيل. ابدأه من جديد.',
  'error.download.not_retryable': 'يمكن إعادة محاولة التنزيلات الفاشلة أو الملغاة فقط.',
  'error.download.not_restartable':
    'يمكن إعادة بدء التنزيلات الفاشلة أو الملغاة أو المتوقفة مؤقتًا فقط من الصفر.',
  'error.download.range_rejected':
    'رفض الخادم نطاق التنزيل (HTTP 416). أعد البدء من الصفر لتنزيل الملف مرة أخرى.',
  'error.download.not_found': 'هذا التنزيل لم يعد في قائمة الانتظار.',
  'error.setting.download_dir': 'اختر مجلد تنزيل بمسار مطلق، موجودًا أو قابلًا للإنشاء.',
  'error.setting.proxy':
    'رابط الوسيط غير صالح. استخدم http أو https أو socks4 أو socks4a أو socks5 أو socks5h.',
  'error.setting.template': 'قالب اسم الملف فارغ أو غير صالح.',
  'error.setting.video':
    'لا يمكن الجمع بين ترميز الفيديو وهذه الحاوية. اختر H.264 مع MP4 أو MKV، أو WebM مع VP9 أو AV1.',
  'error.archive.failed': 'فشل التغليف. تحقق من اسم الأرشيف وصيغته وكلمة المرور.',
  'error.url.invalid': 'أدخل رابطًا صالحًا يبدأ بـ http:// أو https://.',
  'error.setting.invalid': 'إحدى الإعدادات غير صالحة. تحقق من الخيارات المحددة وحاول مرة أخرى.',
  'error.error.generic': 'حدث خطأ ما. تحقق من التفاصيل وحاول مرة أخرى.',
};

export type ExtensionTranslationKey = keyof typeof en;

const dicts: Record<string, Dict> = { en, ar, ru, 'zh-CN': zhCN, fr, hi };

export const EXTENSION_LANGUAGES: ExtensionLanguage[] = ['en', 'ar', 'ru', 'zh-CN', 'fr', 'hi'];

export function isExtensionLanguage(value: unknown): value is ExtensionLanguage {
  return typeof value === 'string' && (EXTENSION_LANGUAGES as string[]).includes(value);
}

export interface LanguageChoice {
  value: 'auto' | ExtensionLanguage;
  labelKey: string;
}

/** Auto plus the six UI languages, shared by the popup, options and onboarding pickers. */
export const LANGUAGE_CHOICES: LanguageChoice[] = [
  { value: 'auto', labelKey: 'langAuto' },
  { value: 'en', labelKey: 'langEn' },
  { value: 'ar', labelKey: 'langAr' },
  { value: 'ru', labelKey: 'langRu' },
  { value: 'zh-CN', labelKey: 'langZhCn' },
  { value: 'fr', labelKey: 'langFr' },
  { value: 'hi', labelKey: 'langHi' },
];

export function fillLanguageOptions(select: HTMLSelectElement, value: string) {
  select.replaceChildren();
  for (const choice of LANGUAGE_CHOICES) {
    const option = document.createElement('option');
    option.value = choice.value;
    option.textContent = t(choice.labelKey);
    select.append(option);
  }
  select.value = LANGUAGE_CHOICES.some((choice) => choice.value === value) ? value : 'auto';
}

/** Maps a browser UI locale onto the closest supported extension language. */
export function detectLanguage(): ExtensionLanguage {
  const raw = (browser.i18n.getUILanguage() || navigator.language || 'en')
    .toLowerCase()
    .replaceAll('_', '-');
  if (raw.startsWith('ar')) return 'ar';
  if (raw.startsWith('ru')) return 'ru';
  if (raw.startsWith('zh')) return 'zh-CN';
  if (raw.startsWith('fr')) return 'fr';
  if (raw.startsWith('hi')) return 'hi';
  return 'en';
}

let active: ExtensionLanguage = 'en';

export async function initI18n(): Promise<ExtensionLanguage> {
  const settings = await getSettings();
  active =
    settings.language === 'auto'
      ? detectLanguage()
      : isExtensionLanguage(settings.language)
        ? settings.language
        : 'en';
  return active;
}

export function language(): ExtensionLanguage {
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


/** Translates a stable backend error code, falling back to a short detail line. */
export function errorText(
  code: string | undefined,
  detail: string | undefined,
  limit = 90,
): string {
  const key = code ? `error.${code}` : '';
  const template = key ? (dicts[active]?.[key] ?? en[key]) : undefined;
  if (template) return shortError(template, limit);
  return shortError((detail || '').trim() || t('failed'), limit);
}
