/* Shared shape for the per-language SEO metadata in each locale module. */
export interface LocaleMeta {
  title: string;
  description: string;
  ogAlt: string;
  ogLocale: string;
  keywords: string;
}
