# معمارية H-TerminalRust (v3.1.0)

## مخطط الاعتمادية بين الحزم (7 حزم)

```mermaid
flowchart TD
    app["hterminal-app (winit + wgpu + cosmic-text)"]
    pty["hterminal-pty (جلسات portable-pty)"]
    plugins["hterminal-plugins (محمّل إضافات JSON)"]
    engine["hterminal-engine (محلل VT + حالة + مخزن + إدخال)"]
    platform["hterminal-platform (واجهات Linux / Windows)"]
    arabic["hterminal-arabic (Unicode + تشكيل + UAX #9 BiDi)"]
    core["hterminal-core (إعدادات، سمات، أمان، تصدير، سجل)"]

    app --> core
    app --> arabic
    app --> engine
    app --> platform
    app --> pty
    app --> plugins
    pty --> core
    pty --> engine
    pty --> platform
    plugins --> core
    platform --> core
    engine --> core
    engine --> arabic
```

لا توجد اعتماديات دائرية؛ كل حزمة تملك حدوداً واضحة ومسؤولية محددة وتُبنى وتُختبر بشكل مستقل.

## مسؤوليات الحزم

1. **`hterminal-core`**: المسارات، البيانات الوصفية، الإعدادات مع ترحيل v1/v2 والنسخ الاحتياطي التلقائي، السمات والأسماء المستعارة القديمة، استعادة الجلسات المتداخلة، إدارة ملفات Shell، الحماية الأمنية (`SecurityGuard`)، التصدير الآمن، سجل الأوامر المحلي، ومسجل JSONL.
2. **`hterminal-arabic`**: نطاقات Unicode العربية وExtended-C، تقسيم العناقيد الصوتية (grapheme clusters)، التشكيل السياقي وربط اللام والألف (مع إصلاح `U+06C3`)، تخطيط UAX #9 BiDi عبر `unicode-bidi`، واستخراج التحديد حسب أعمدة الخلايا.
3. **`hterminal-engine`**: محلل `VtParser` المتدفق (ISO 8613-6 `:`، تسلسلات C1 الآمنة، مسار سريع لـ ASCII)، آلة حالة `TerminalState` (الشاشة الرئيسية والبديلة، `DECSTBM`، `DECOM`، `DECSCUSR`، رسوم DEC، الفأرة والتركيز، روابط `OSC 8` الآمنة مع حظر `OSC 52`)، مخزن `TerminalBuffer` مع إعادة التدفق عند تغيير الحجم وعداد `revision` لكل سطر، ومشفّر الإدخال `InputEncoder`.
4. **`hterminal-platform`**: تعزل جميع كتل `unsafe` في مساحة العمل بالكامل داخل `linux.rs` و`windows.rs` مع تعليق `// SAFETY:` صريح لكل كتلة. تغطي كشف البيئة والقذائف و`IUTF8` وإشارات مجموعات العمليات على Linux، و`RtlGetVersion` وDWM و`ChildJobObject` والسجل/WSL على Windows، وفاتح الروابط الآمن بدون Shell.
5. **`hterminal-pty`**: إدارة جلسات `portable-pty` مع ضبط `LANG` إلى UTF-8 وتنظيف محدد بزمن (500 مللي ثانية) عند الإغلاق.
6. **`hterminal-plugins`**: محمّل إضافات تصريحي `.hterminal-plugin.json` (API v1، حد 64 KB، رفض الروابط الرمزية، التحقق من الصلاحيات ورفض ESC الخام وقائمة SHA-256 اختيارية) مع أمرين مدمجين.
7. **`hterminal-app`**: واجهة سطح المكتب (`h-terminal`) عبر `winit` و`wgpu` و`cosmic-text`، مع تراجع برمجي للرسوميات وذاكرة LRU من 512 صفاً لتشكيل النصوص العربية.

## القرارات المعمارية الرئيسية (ADRs)

- **ADR-01**: الإبقاء على `winit` + `wgpu` + `cosmic-text` بدلاً من التحول لإطار UI آخر للحفاظ على خط الأساس المختبر وللتحكم المباشر بدمج خلفيات الصفوف وتشكيل HarfBuzz.
- **ADR-02**: إبقاء `portable-pty` معزَّزاً بطبقة `hterminal-platform` الأصلية لإغلاق فجوات دورة الحياة والتكامل الأصلي.
- **ADR-03**: استبدال تحميل `.dll` غير الآمن بنظام إضافات تصريحي بصلاحيات وقائمة بصمات SHA-256.
- **ADR-04**: توسيع مساحة العمل من 5 إلى 7 حزم فعلية بدون حزم فارغة.
- **ADR-05**: تغليف `AppSettings` داخل `Box` في `ModalState::Settings` لتقليص حجم `enum ModalState` على المكدس.
- **ADR-06**: حظر/تجاهل `OSC 52` لمنع مخرجات الطرفية غير الموثوقة من التلاعب بالحافظة.

## نموذج التزامن والخيوط

- خيط قراءة خلفي مستقل لكل جلسة PTY يقرأ المخرجات ويمررها إلى `VtParser` تحت `Arc<Mutex<TerminalState>>`، ويرد على طلبات DSR/DA، ويضبط علم `AtomicBool` حتى لا تتجمد واجهة المستخدم تحت المخرجات الكثيفة.
- خيط واجهة `winit` يعيد الرسم فقط عند التغيير أو التفاعل، مستفيداً من ذاكرة LRU المعتمدة على `revision` لكل سطر.
