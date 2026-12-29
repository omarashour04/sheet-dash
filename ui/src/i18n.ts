// The words on the screen, in both languages. The words about the data come from Rust.

export type Lang = 'en' | 'ar';

const WORDS = {
  open: ['Open another file', 'فتح ملف آخر'],
  assumed: ['What I assumed', 'ما افترضته'],
  export: ['Export', 'تصدير'],
  settings: ['Settings', 'الإعدادات'],
  light: ['Light', 'فاتح'],
  dark: ['Dark', 'داكن'],
  toLight: ['Switch to light mode', 'التبديل إلى الوضع الفاتح'],
  toDark: ['Switch to dark mode', 'التبديل إلى الوضع الداكن'],
  dropTitle: ['Drop a spreadsheet here', 'أفلِت جدول البيانات هنا'],
  dropText: ['Excel or CSV. The dashboard builds itself, and nothing leaves this PC.', 'ملف Excel أو CSV. تُبنى لوحة المعلومات تلقائيًا، ولا يغادر أي شيء هذا الجهاز.'],
  openFile: ['Open a file', 'افتح ملفًا'],
  dropToOpen: ['Drop to open', 'أفلِت للفتح'],
  reading: ['Reading {0}…', 'جارٍ قراءة {0}…'],
  standsOut: ['What stands out', 'أبرز الملاحظات'],
  close: ['Close', 'إغلاق'],
  cancel: ['Cancel', 'إلغاء'],
  table: ['Table', 'جدول'],
  chart: ['Chart', 'مخطط'],
  period: ['Period', 'الفترة'],
  column: ['Column', 'العمود'],
  share: ['Share', 'النسبة'],
  first200: ['The first 200 rows', 'أول 200 صف'],
  noMatch: ['No rows match these filters.', 'لا توجد صفوف تطابق هذه الفلاتر.'],
  about: ['About', 'عن'],
  aboutLabel: ['What the dashboard is about', 'ما الذي تدور حوله لوحة المعلومات'],
  to: ['to', 'إلى'],
  dateFrom: ['{0} from', '{0} من'],
  dateTo: ['{0} to', '{0} إلى'],
  all: ['All', 'الكل'],
  chosen: ['{0} chosen', 'المحدد: {0}'],
  clearFilters: ['Clear filters', 'مسح الفلاتر'],
  rows: ['{0} rows', 'الصفوف: {0}'],
  rowsOf: ['{0} of {1} rows', 'الصفوف: {0} من {1}'],
  columns: ['{0} columns', 'الأعمدة: {0}'],
  sheetNamed: ['sheet “{0}”', 'الورقة «{0}»'],
  exported: ['exported dashboard', 'لوحة مُصدَّرة'],

  // Questions
  askLabel: ['Questions about this file', 'أسئلة عن هذا الملف'],
  askTitle: ['Before I make your dashboard', 'قبل أن أنشئ لوحة المعلومات'],
  askMore: ['One more thing', 'سؤال آخر'],
  askIntro: ['My guesses are already chosen. Change what’s wrong, then continue.', 'اخترت تخميناتي مسبقًا. غيّر ما هو خطأ ثم تابع.'],
  askNothing: ['There is nothing to choose in this file.', 'لا يوجد ما تختاره في هذا الملف.'],
  myGuess: ['my guess', 'تخميني'],
  lastTime: ['last time', 'المرة السابقة'],
  make: ['Make my dashboard', 'أنشئ لوحة المعلومات'],
  lastAnswers: ['Your answers from last time are already chosen.', 'إجاباتك من المرة السابقة مختارة مسبقًا.'],

  // What I assumed
  nothingGuessed: ['Nothing needed guessing.', 'لم يحتج أي شيء إلى تخمين.'],
  askAgain: ['Ask me the questions again', 'اسألني الأسئلة مرة أخرى'],
  undoAll: ['Undo all my corrections', 'التراجع عن كل تصحيحاتي'],
  saved: ['Your corrections are saved on this PC and used again for files with the same columns.', 'تصحيحاتك محفوظة على هذا الجهاز وتُستخدم مجددًا للملفات ذات الأعمدة نفسها.'],
  notSaved: ['Your corrections couldn’t be saved, so they only last until you close this file.', 'تعذّر حفظ تصحيحاتك، فهي باقية فقط حتى تغلق هذا الملف.'],
  columnsTitle: ['Columns', 'الأعمدة'],
  sure: ['Sure', 'متأكد'],
  fairlySure: ['Fairly sure', 'متأكد إلى حد ما'],
  guess: ['A guess', 'تخمين'],
  addedUp: ['added up, because {0}', 'تُجمع، لأن {0}'],
  averaged: ['averaged, because {0}', 'يُحسب متوسطها، لأن {0}'],
  sheet: ['Sheet', 'الورقة'],
  headerRow: ['Header row (0 for none)', 'صف العناوين (0 إن لم يوجد)'],
  totalsAgain: ['Set total rows aside again', 'استبعد صفوف الإجماليات مجددًا'],
  doMultiply: ['Multiply them', 'اضربهما'],
  dontMultiply: ['Don’t multiply them', 'لا تضربهما'],
  notTotals: ['These weren’t totals, count them', 'هذه ليست إجماليات، احسبها'],
  typeOf: ['Type of {0}', 'نوع {0}'],
  sumOrAverage: ['Sum or average {0}', 'جمع أم متوسط {0}'],
  dateOrderIn: ['Date order in {0}', 'ترتيب التاريخ في {0}'],
  date: ['Date', 'تاريخ'],
  money: ['Money', 'مبلغ'],
  number: ['Number', 'رقم'],
  percentage: ['Percentage', 'نسبة مئوية'],
  category: ['Category', 'فئة'],
  place: ['Place', 'مكان'],
  id: ['ID', 'رقم تعريف'],
  freeText: ['Free text', 'نص حر'],
  sumIt: ['Sum it', 'اجمعه'],
  averageIt: ['Average it', 'احسب متوسطه'],
  dayFirst: ['Day first (3/4 is 3 April)', 'اليوم أولًا (3/4 هو 3 أبريل)'],
  monthFirst: ['Month first (3/4 is 4 March)', 'الشهر أولًا (3/4 هو 4 مارس)'],

  // Saving
  exportTitle: ['Export this dashboard', 'تصدير لوحة المعلومات'],
  fmtPdf: ['PDF', 'PDF'],
  fmtPng: ['Picture (PNG)', 'صورة (PNG)'],
  fmtJpg: ['Picture (JPEG)', 'صورة (JPEG)'],
  fmtPptx: ['PowerPoint', 'PowerPoint'],
  fmtXlsx: ['Excel', 'Excel'],
  fmtHtml: ['Web page', 'صفحة ويب'],
  pdfText: ['Pages to print or send, showing the dashboard as it is now.', 'صفحات للطباعة أو الإرسال، تعرض لوحة المعلومات كما هي الآن.'],
  pngText: ['The whole dashboard as one sharp image.', 'لوحة المعلومات كاملة في صورة واحدة واضحة.'],
  jpgText: ['One image in a smaller file.', 'صورة واحدة في ملف أصغر.'],
  pptxText: ['A title slide, then one slide for each chart.', 'شريحة عنوان، ثم شريحة لكل مخطط.'],
  xlsxText: [
    'A summary, a sheet with a real Excel chart for each chart, and the data. The file holds every row of these columns: {0}. Anyone you give it to can read them.',
    'ملخص، وورقة بمخطط Excel حقيقي لكل مخطط، ثم البيانات. يحتوي الملف على كل صفوف هذه الأعمدة: {0}. يستطيع أي شخص تعطيه الملف قراءتها.',
  ],
  htmlText: [
    'Interactive, with filters; opens in any browser without internet. The file holds every row of these columns: {0}. Anyone you give it to can read them.',
    'تفاعلية مع الفلاتر، وتُفتح في أي متصفح دون إنترنت. يحتوي الملف على كل صفوف هذه الأعمدة: {0}. يستطيع أي شخص تعطيه الملف قراءتها.',
  ],
  quality: ['Quality', 'الجودة'],
  qStandard: ['Standard', 'عادية'],
  qHigh: ['High', 'عالية'],
  qBest: ['Very high', 'عالية جدًا'],
  pageSize: ['Page size', 'حجم الصفحة'],
  a4: ['A4', 'A4'],
  a3: ['A3', 'A3'],
  oneLong: ['One long page', 'صفحة طويلة واحدة'],
  saving: ['Saving…', 'جارٍ الحفظ…'],
  chooseWhere: ['Choose where to save', 'اختر مكان الحفظ'],
  savedTo: ['Saved {0}', 'تم الحفظ: {0}'],
  preparing: ['Preparing…', 'جارٍ التجهيز…'],
  qrButton: ['QR code for phone', 'رمز QR للهاتف'],
  qrKinds: ['For a web page, PDF or picture', 'لصفحة الويب وPDF والصور فقط'],
  qrTitle: ['Scan with your phone', 'امسح الرمز بهاتفك'],
  qrSame: ['Your phone must be on the same Wi-Fi as this PC. Nothing goes to the internet.', 'يجب أن يكون هاتفك على شبكة الواي فاي نفسها. لا يُرسل شيء إلى الإنترنت.'],
  qrWho: [
    'The link works while this window is open, for {0} minutes at most. Anyone on this Wi-Fi who has it can open the file.',
    'يعمل الرابط ما دامت هذه النافذة مفتوحة، ولمدة {0} دقائق على الأكثر. يستطيع أي شخص على هذه الشبكة لديه الرابط فتح الملف.',
  ],
  qrRows: ['This web page holds every row of your data.', 'تحتوي صفحة الويب هذه على كل صفوف بياناتك.'],
  qrBlocked: [
    'Phone can’t open it? Allow sheet-dash through Windows Firewall, for public networks too if Windows calls this Wi-Fi public.',
    'لا يفتح على الهاتف؟ اسمح لـ sheet-dash في جدار حماية Windows، وللشبكات العامة أيضًا إذا كان Windows يعدّ هذه الشبكة عامة.',
  ],
  qrClosed: ['The link has closed. Make a new code from Export.', 'أُغلق الرابط. أنشئ رمزًا جديدًا من زر التصدير.'],

  // Settings
  back: ['Back', 'رجوع'],
  language: ['Language', 'اللغة'],
  languageText: ['Used for the whole app and for what it writes about your data.', 'تُستخدم في التطبيق كله وفي كل ما يكتبه عن بياناتك.'],
  automatic: ['Automatic', 'تلقائي'],
  automaticText: ['Arabic for an Arabic file, otherwise the language of Windows', 'العربية للملف العربي، وإلا فلغة Windows'],
  appearance: ['Appearance', 'المظهر'],
  mode: ['Light or dark', 'فاتح أم داكن'],
  likeWindows: ['Like Windows', 'مثل Windows'],
  motion: ['Animations', 'الحركة'],
  motionOn: ['On', 'مفعّلة'],
  motionOff: ['Off', 'متوقفة'],
  colourTheme: ['Colour theme', 'ألوان المظهر'],
  useAi: ['Use with AI', 'الاستخدام مع الذكاء الاصطناعي'],
  remembered: ['Remembered files', 'الملفات المحفوظة'],
  rememberedText: ['Answers and chart changes are kept on this PC for files with the same columns. Kinds of file remembered: {0}.', 'تُحفظ إجاباتك وتعديلات المخططات على هذا الجهاز للملفات ذات الأعمدة نفسها. عدد أنواع الملفات المحفوظة: {0}.'],
  forget: ['Forget everything remembered', 'انسَ كل ما هو محفوظ'],
  forgetSure: ['Click again to forget it all', 'انقر مرة أخرى لمسح الكل'],
  privacy: ['Your data', 'بياناتك'],
  privacyText: ['sheet-dash works fully offline. It never changes your file and sends nothing anywhere. Settings are kept in {0}', 'يعمل sheet-dash دون إنترنت تمامًا. لا يغيّر ملفك أبدًا ولا يرسل أي شيء. تُحفظ الإعدادات في {0}'],
  aboutApp: ['About', 'عن التطبيق'],
  version: ['sheet-dash {0}, by Whobuiltdis', 'sheet-dash {0}، من Whobuiltdis'],

  // Themes
  topBar: ['Top bar', 'الشريط العلوي'],
  buttons: ['Buttons', 'الأزرار'],
  background: ['Background', 'الخلفية'],
  cards: ['Cards', 'البطاقات'],
  text: ['Text', 'النص'],
  softText: ['Soft text', 'النص الثانوي'],
  importTheme: ['Import a theme file…', 'استيراد ملف ألوان…'],
  makeOwn: ['Make your own', 'اصنع ألوانك'],
  lightColours: ['These are the light mode colours. Switch to dark mode to set the others.', 'هذه ألوان الوضع الفاتح. بدّل إلى الوضع الداكن لضبط الأخرى.'],
  darkColours: ['These are the dark mode colours. Switch to light mode to set the others.', 'هذه ألوان الوضع الداكن. بدّل إلى الوضع الفاتح لضبط الأخرى.'],
  name: ['Name', 'الاسم'],
  chartColour: ['Chart {0}', 'المخطط {0}'],
  saveTheme: ['Save theme', 'حفظ الألوان'],
  saveFile: ['Save as a file…', 'حفظ كملف…'],
  deleteTheme: ['Delete “{0}”', 'حذف «{0}»'],
  deleteSure: ['Click again to delete it', 'انقر مرة أخرى للحذف'],
  myTheme: ['My {0}', '{0} الخاص بي'],

  // AI
  aiText: ['Connect an AI assistant on this PC, then ask it things like “make a dashboard from sales.xlsx” or “make me a dark green theme”.', 'صِل مساعد ذكاء اصطناعي على هذا الجهاز، ثم اطلب منه مثلًا: «أنشئ لوحة معلومات من sales.xlsx» أو «اصنع لي ألوانًا خضراء داكنة».'],
  aiClaudeCode: ['Claude Code: run this once.', 'Claude Code: شغّل هذا مرة واحدة.'],
  aiOthers: ['Claude Desktop and others: add this to their MCP settings.', 'Claude Desktop وغيره: أضف هذا إلى إعدادات MCP.'],
  aiNote: ['What the assistant reads goes to the company that runs it: column names, totals, category names and the facts on the dashboard. It never gets the raw rows, and it cannot change or replace your files.', 'ما يقرؤه المساعد يذهب إلى الشركة التي تشغّله: أسماء الأعمدة والإجماليات وأسماء الفئات والملاحظات. لا يحصل على الصفوف الخام أبدًا، ولا يستطيع تغيير ملفاتك أو استبدالها.'],
  copy: ['Copy', 'نسخ'],
  copied: ['Copied', 'تم النسخ'],
  copyByHand: ['Select the text and press Ctrl+C', 'حدّد النص واضغط Ctrl+C'],
  damaged: ['The data in this file is damaged.', 'البيانات في هذا الملف تالفة.'],

  // Undo
  undo: ['Undo (Ctrl+Z)', 'تراجع (Ctrl+Z)'],
  redo: ['Redo (Ctrl+Y)', 'إعادة (Ctrl+Y)'],
  removed: ['Chart removed.', 'أُزيل المخطط.'],
  bringBack: ['Bring it back', 'أعده'],

  // Changing charts
  edit: ['Change', 'تعديل'],
  editChart: ['Change chart', 'تعديل المخطط'],
  done: ['Done', 'تم'],
  chartType: ['Chart type', 'نوع المخطط'],
  columnsStyle: ['Columns', 'أعمدة'],
  barsStyle: ['Bars', 'أشرطة'],
  lineStyle: ['Line', 'خط'],
  areaStyle: ['Area', 'مساحة'],
  donutStyle: ['Donut', 'حلقة'],
  pieStyle: ['Pie', 'دائرة'],
  dotsStyle: ['Dots', 'نقاط'],
  shows: ['Shows', 'يعرض'],
  kindTrend: ['Change over time', 'التغيّر عبر الزمن'],
  kindBars: ['Comparison by category', 'المقارنة حسب فئة'],
  kindStacked: ['Over time, split by category', 'عبر الزمن مقسّمًا حسب فئة'],
  kindWeekday: ['Days of the week', 'أيام الأسبوع'],
  kindHistogram: ['How values are spread', 'توزيع القيم'],
  kindScatter: ['Two numbers against each other', 'رقمان مقابل بعضهما'],
  kindCompare: ['Columns side by side', 'أعمدة جنبًا إلى جنب'],
  value: ['Value', 'القيمة'],
  rowCount: ['Number of rows', 'عدد الصفوف'],
  how: ['Added up how', 'طريقة الحساب'],
  groupBy: ['Group by', 'التجميع حسب'],
  splitBy: ['Split by', 'التقسيم حسب'],
  across: ['Across', 'المحور الأفقي'],
  order: ['Order', 'الترتيب'],
  largest: ['Largest first', 'الأكبر أولًا'],
  smallest: ['Smallest first', 'الأصغر أولًا'],
  byName: ['By name', 'حسب الاسم'],
  atMost: ['Show at most', 'أقصى عدد'],
  colour: ['Colour', 'اللون'],
  valuesOn: ['Values on the chart', 'القيم على المخطط'],
  shown: ['Shown', 'ظاهرة'],
  hidden: ['Hidden', 'مخفية'],
  width: ['Width', 'العرض'],
  half: ['Half', 'نصف'],
  full: ['Full row', 'صف كامل'],
  chartTitle: ['Title', 'العنوان'],
  earlier: ['Move earlier', 'تقديم'],
  later: ['Move later', 'تأخير'],
  removeChart: ['Remove chart', 'إزالة المخطط'],
  addChart: ['Add a chart', 'إضافة مخطط'],
  resetCharts: ['Back to the automatic charts', 'العودة إلى المخططات التلقائية'],
} as const;

export type Word = keyof typeof WORDS;

let current: Lang = 'en';

export const lang = () => current;

/** Sets the language and the direction of the whole window. */
export function setLanguage(next: Lang) {
  current = next;
  document.documentElement.lang = next;
  document.documentElement.dir = next === 'ar' ? 'rtl' : 'ltr';
  document.documentElement.style.setProperty('--drop-text', JSON.stringify(t('dropToOpen')));
}

export function t(word: Word, ...values: (string | number)[]): string {
  return values.reduce<string>((text, value, i) => text.replace(`{${i}}`, () => String(value)), WORDS[word][current === 'ar' ? 1 : 0]);
}

/** A sentence that may mix both scripts, read in the direction of the current language. */
export function phrase(text: string): HTMLElement {
  const node = document.createElement('bdi');
  node.dir = current === 'ar' ? 'rtl' : 'ltr';
  node.textContent = text;
  return node;
}

/** The language Windows shows programs in. */
export const systemLanguage = (): Lang => (navigator.language.toLowerCase().startsWith('ar') ? 'ar' : 'en');
