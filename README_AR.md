# H-TerminalRust (v3.1.0)

محاكي طرفية حديث وآمن ومسرّع ببطاقة الرسوميات، **بدعم أصيل للغة العربية وBiDi**، أُعيد بناؤه بالكامل بلغة **Rust** (`winit` + `wgpu` + `cosmic-text` + `portable-pty` + واجهات النظام الأصلية)، دون أي اعتماد تشغيلي على `.NET` أو C# أو WPF أو Avalonia.

[English README](README.md)

## أبرز القدرات

- **رسم GPU مسرّع (`wgpu` + `cosmic-text`)**: خط أنابيب WGSL مع أطلس رموز ديناميكي، وتراجع تلقائي إلى محوّل رسوميات برمجي (software adapter)، وذاكرة تخزين مؤقت LRU (512 صفاً) لتشكيل الأسطر، وخلفيات صفوف مدمجة بالكامل، وخطوط تسطير (`underline` / `double` / `curly`) وشطب، ودعم صور الخلفية المتحقق منها، وتشكيل عربي فعلي عبر HarfBuzz/`rustybuzz`.
- **محرك عربي وUAX #9 BiDi متقدم**: يحافظ على الترتيب المنطقي الأصلي لنص Unicode داخل الذاكرة والبحث والسجل والنسخ/اللصق وإدخال الـ Shell. يتضمن تحديد خلايا واعي بعرض الأعمدة (للعلامات التشكيلية والرموز المزدوجة)، وتغطية الأحرف العربية والفارسية والأردية والمغاربية ونطاق Extended-C (بما فيها إصلاح `U+06C3`)، وربط اللام والألف، وعكس الأقواس، ودعم العلامات القرآنية والإيموجي ZWJ.
- **حماية أمنية افتراضية**: نافذة تأكيد لصق ثنائية اللغة مانعة للتنفيذ المباشر، وتجريد تسلسلات اختراق اللصق (`\x1b`، `\u{009B}`، `200~`/`201~`)، وقائمة سماح لروابط `http`/`https` الآمنة مع حظر `OSC 52`، ورفض مسارات UNC وحقن الأوامر، والتحقق من امتدادات صور الخلفية، وتصدير HTML/Markdown آمن، وتصفية الأسرار من سجل الأوامر، ونسخ احتياطي تلقائي قبل ترحيل إعدادات v1/v2.
- **تكامل أصلي للأنظمة (`hterminal-platform` + `hterminal-pty`)**:
  - **Linux**: PTY قياسي مع تفعيل `IUTF8`، وتنظيف مجموعات العمليات (`SIGHUP`/`SIGKILL`/`SIGTERM`)، وكشف `/etc/os-release` وWayland/X11، واكتشاف القذائف مع إزالة تكرار usrmerge.
  - **Windows**: ConPTY مع `ChildJobObject` لإغلاق العمليات الفرعية تلقائياً، والتحقق من إصدار النظام عبر `RtlGetVersion`، ومواد خلفية DWM (Mica/Acrylic/Dark/Rounded)، واكتشاف القذائف وWSL من السجل.
- **واجهة سطح مكتب متكاملة (`hterminal-app`)**: نوافذ متعددة، شريط تبويبات مع التثبيت والسحب وإعادة الترتيب وقائمة السياق والنقر الأوسط، تقسيم شاشة عمودي وأفقي متداخل مع فواصل قابلة للسحب، شريط أدوات قابل للتخصيص، قائمة اختيار ملفات Shell، شريط بحث تزايدي (`Aa` وعداد وسابق/تالي)، لوحة أوامر تفاعلية، شريط أوامر سريع مع اقتراحات محلية، نافذة إعدادات بأربع تبويبات (المظهر والخطوط + منشئ السمات المخصصة + صورة الخلفية، العربية والسلوك، إدارة ملفات Shell، الاختصارات والشريط)، نافذة حول مع إشعارات الطرف الثالث، وواجهة ثنائية اللغة (العربية/الإنجليزية).
- **نظام إضافات تصريحي معزول (`hterminal-plugins`)**: تحميل ملفات `.hterminal-plugin.json` بأمان (إصدار API v1، حد 64 KB، رفض الروابط الرمزية، فحص الصلاحيات، رفض تسلسلات ESC الخام، وقائمة بصمات SHA-256 اختيارية) بدلاً من تحميل مكتبات `.dll` غير الآمنة.

## هيكلة مساحة العمل (7 حزم)

| الحزمة | المسؤولية |
| --- | --- |
| `hterminal-core` | المسارات، البيانات الوصفية، السمات والأسماء المستعارة القديمة، الإعدادات وترحيل v1/v2، استعادة الجلسات، الملفات الشخصية، الحماية الأمنية، التصدير، السجل، ومسجل JSONL |
| `hterminal-arabic` | نطاقات Unicode العربية، تقسيم العناقيد الصوتية (grapheme clusters)، التشكيل السياقي، ربط `لا`، تخطيط UAX #9 BiDi، واستخراج التحديد حسب أعمدة الخلايا |
| `hterminal-engine` | محلل VT500/xterm/ISO 8613-6/OSC-8، آلة حالة الطرفية (BCE و`DECOM` و`DECSCUSR` وDEC Graphics وتتبع الفأرة والتركيز)، مخزن السجل وإعادة التدفق (reflow)، ومشفّر الإدخال |
| `hterminal-platform` | كشف قدرات النظام، تكامل Linux، تكامل Windows (DWM/Job Objects/Registry/WSL)، وفاتح الروابط الآمن بدون Shell |
| `hterminal-pty` | اكتشاف القذائف وإدارة جلسات `portable-pty` مع تنظيف محدد بزمن |
| `hterminal-plugins` | تحميل إضافات JSON التصريحية، الصلاحيات، التحقق عبر SHA-256، والأوامر المدمجة |
| `hterminal-app` | تطبيق الطرفية الرسومي (`h-terminal`) عبر `winit` و`wgpu` و`cosmic-text` |

## الاختصارات الرئيسية

| الاختصار | الوظيفة |
| --- | --- |
| `Ctrl+Shift+T` | تبويب جديد |
| `Ctrl+Shift+W` | إغلاق اللوحة / التبويب النشط |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | التبويب التالي / السابق |
| `Ctrl+Shift+N` | نافذة جديدة |
| `Alt+Shift+D` / `Alt+Shift+E` | تقسيم عمودي / أفقي |
| `Ctrl+Shift+F` | إظهار/إخفاء شريط البحث التزايدي |
| `Ctrl+Shift+P` | لوحة الأوامر |
| `Ctrl+Shift+C` / `V` | نسخ منطقي / لصق محمي |
| `Ctrl+Shift+K` | مسح الشاشة والسجل |
| `Ctrl+Shift+M` | تبديل السمة |
| `Ctrl+,` | فتح الإعدادات |
| `Ctrl+Plus` / `Minus` / `0` | تكبير / تصغير / إعادة ضبط الخط (`14.0pt`) |
| `F11` | ملء الشاشة |
| `Ctrl+Click` على رابط | فتح رابط `http`/`https` موثّق بأمان |

## البناء والتحقق

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --bin h-terminal
```

## التوثيق

- المعمارية: [ARCHITECTURE.md](ARCHITECTURE.md) | [ARCHITECTURE_AR.md](ARCHITECTURE_AR.md)
- التدقيق والتكافؤ: [MIGRATION_RECOVERY_AUDIT.md](docs/MIGRATION_RECOVERY_AUDIT.md)، [ORIGINAL_PROJECT_AUDIT.md](docs/ORIGINAL_PROJECT_AUDIT.md)، [FEATURE_PARITY_MATRIX.md](docs/FEATURE_PARITY_MATRIX.md)، [RUST_MIGRATION_REPORT.md](docs/RUST_MIGRATION_REPORT.md)
- الأدلة: [BUILD_GUIDE.md](docs/BUILD_GUIDE.md)، [INSTALLATION_WINDOWS.md](docs/INSTALLATION_WINDOWS.md)، [INSTALLATION_LINUX.md](docs/INSTALLATION_LINUX.md)
- التقارير الفنية: [ARABIC_RTL_IMPLEMENTATION.md](docs/ARABIC_RTL_IMPLEMENTATION.md)، [SECURITY_AUDIT.md](docs/SECURITY_AUDIT.md)، [PERFORMANCE_REPORT.md](docs/PERFORMANCE_REPORT.md)، [TESTING_REPORT.md](docs/TESTING_REPORT.md)
- الإصدارات والتراخيص: [CHANGELOG.md](CHANGELOG.md)، [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)، [SECURITY.md](SECURITY.md)

## الرخصة

رخصة MIT — راجع ملف [LICENSE](LICENSE).
