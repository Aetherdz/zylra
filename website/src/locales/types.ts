/* Shared shape for the per-language SEO metadata in each locale module. */
export interface LocaleMeta {
  title: string;
  description: string;
  ogAlt: string;
  ogLocale: string;
  keywords: string;
}

/* Copy for the Windows extension help page (/windows-extension-help/). One
   object per language, appended to each locale module. */
export type HelpCopy = {
  crumbHome: string;
  crumbExtension: string;
  crumbHelp: string;
  eyebrow: string;
  title: string;
  lead: string;
  updated: string;
  shotAlt: string;
  shotCaption: string;
  shotBadge: string;
  whyTitle: string;
  whyLead: string;
  reason1Title: string;
  reason1Body: string;
  reason2Title: string;
  reason2Body: string;
  fixTitle: string;
  fixLead: string;
  step1Title: string;
  step1Body: string;
  step2Title: string;
  step2Body: string;
  step3Title: string;
  step3Body: string;
  step4Title: string;
  step4Body: string;
  step5Title: string;
  step5Body: string;
  afterLabel: string;
  afterNote: string;
  cardTitle: string;
  cardBrowser: string;
  cardStatus: string;
  cardButton: string;
  cardElevated: string;
  cardUnpackedTitle: string;
  cardUnpackedHint: string;
  stillTitle: string;
  still1: string;
  still2: string;
  still3: string;
  scriptLabel: string;
  docsLink: string;
  ctaDownload: string;
  ctaExtension: string;
};
