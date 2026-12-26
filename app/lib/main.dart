import 'dart:io';
import 'dart:typed_data' show BytesBuilder;
import 'dart:ui' as ui;

import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_picker/file_picker.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'converter.dart';

part 'preview.dart';
part 'settings.dart';
part 'drop_area.dart';

const _background = Color(0xff101214);
const _panel = Color(0xff191c1e);
const _line = Color(0xff34393c);
const _muted = Color(0xffb0b7bb);
const _accent = Color(0xffd5fa7a);
const _selected = Color(0xff34412b);
const _ink = Color(0xfff1f3f3);
const _caption = TextStyle(color: _muted, fontSize: 12, height: 1.45);
const _label = TextStyle(fontSize: 14, fontWeight: FontWeight.w600);
const _corners = BorderRadius.all(Radius.circular(9));
const _shapeBorder = RoundedRectangleBorder(borderRadius: _corners);

void main(List<String> args) {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(
    PixelStrictApp(
      initialPath: args.where((a) => !a.startsWith('-')).firstOrNull,
    ),
  );
}

class PixelStrictApp extends StatelessWidget {
  const PixelStrictApp({super.key, this.initialPath});
  final String? initialPath;
  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'PixelStrict',
    debugShowCheckedModeBanner: false,
    theme: ThemeData(
      brightness: Brightness.dark,
      scaffoldBackgroundColor: _background,
      colorScheme: const ColorScheme.dark(
        primary: _accent,
        onPrimary: _background,
        secondary: _accent,
        secondaryContainer: _selected,
        onSecondaryContainer: _accent,
        surface: _panel,
        onSurface: _ink,
        onSurfaceVariant: _muted,
        outline: _line,
        outlineVariant: _line,
      ),
      fontFamily: Platform.isWindows ? 'Yu Gothic UI' : null,
      dividerColor: _line,
      dividerTheme: const DividerThemeData(
        space: 1,
        thickness: 1,
        color: _line,
      ),
      inputDecorationTheme: const InputDecorationTheme(
        border: OutlineInputBorder(borderRadius: _corners),
        isDense: true,
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          minimumSize: const Size(44, 48),
          shape: _shapeBorder,
          textStyle: _label,
          padding: const EdgeInsets.symmetric(horizontal: 16),
        ),
      ),
      outlinedButtonTheme: OutlinedButtonThemeData(
        style: OutlinedButton.styleFrom(
          minimumSize: const Size(44, 48),
          shape: _shapeBorder,
          foregroundColor: _ink,
          textStyle: _label,
          padding: const EdgeInsets.symmetric(horizontal: 14),
        ),
      ),
      segmentedButtonTheme: SegmentedButtonThemeData(
        style: SegmentedButton.styleFrom(
          foregroundColor: _muted,
          backgroundColor: _background,
          selectedForegroundColor: _accent,
          selectedBackgroundColor: _selected,
          textStyle: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600),
          minimumSize: const Size(0, 44),
          padding: const EdgeInsets.symmetric(horizontal: 4),
          side: const BorderSide(color: _line),
          shape: _shapeBorder,
        ),
      ),
      tooltipTheme: const TooltipThemeData(
        waitDuration: Duration(milliseconds: 350),
        showDuration: Duration(seconds: 4),
        constraints: BoxConstraints(maxWidth: 260),
        padding: EdgeInsets.symmetric(horizontal: 12, vertical: 8),
      ),
    ),
    home: Workbench(initialPath: initialPath),
  );
}

class Workbench extends StatefulWidget {
  const Workbench({super.key, this.initialPath});
  final String? initialPath;
  @override
  State<Workbench> createState() => _WorkbenchState();
}

class _WorkbenchState extends State<Workbench> {
  late final _version = rootBundle
      .loadString('pubspec.yaml')
      .then(
        (source) => RegExp(
          r'^version:\s*(\S+)',
          multiLine: true,
        ).firstMatch(source)!.group(1)!,
      );
  final _gridController = TextEditingController(text: '64');
  final _previewController = TransformationController();
  final _scroll = ScrollController();
  final _viewerKey = GlobalKey();
  bool _showAfter = false;
  Uint8List? _source;
  String _name = '';
  int _width = 0, _height = 0;
  ConversionResult? _result;
  bool _busy = false, _dragging = false, _manual = false, _median = false;
  bool _removeBackground = false, _trim = false;
  int _colors = 0, _smoothing = 2, _edge = 2, _shape = 2;
  OutputMode _outputMode = OutputMode.preserve;
  String? _error;
  String _activity = '';
  String get _outputName =>
      '${_name.replaceFirst(RegExp(r'\.[^.]+$'), '')}-strict.png';

  @override
  void initState() {
    super.initState();
    if (widget.initialPath != null) {
      WidgetsBinding.instance.addPostFrameCallback(
        (_) => _loadPath(widget.initialPath!),
      );
    }
  }

  @override
  void dispose() {
    _evict(_source);
    _evict(_result?.png);
    _gridController.dispose();
    _previewController.dispose();
    _scroll.dispose();
    super.dispose();
  }

  // Keep Flutter's global image cache from holding earlier full-size previews.
  void _evict(Uint8List? bytes) {
    if (bytes != null) {
      PaintingBinding.instance.imageCache.evict(MemoryImage(bytes));
    }
  }

  void _setResult(ConversionResult? result) {
    _evict(_result?.png);
    _result = result;
    _showAfter = result != null;
  }

  void _change(VoidCallback update) => setState(() {
    update();
    _setResult(null);
    _error = null;
  });

  void _revealPreview() {
    if (_scroll.hasClients && _scroll.offset != 0) _scroll.jumpTo(0);
  }

  Future<void> _guard(String activity, Future<void> Function() action) async {
    if (!mounted || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _activity = activity;
    });
    try {
      await action();
    } catch (error) {
      if (mounted) {
        setState(
          () => _error = switch (error) {
            ImageConversionException() => error.message,
            FileSystemException() => 'ファイルにアクセスできません。ファイルの場所やアクセス権を確認してください。',
            _ => '処理に失敗しました。画像と設定を確認して、もう一度お試しください。',
          },
        );
      }
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        if (_error != null) _revealPreview();
      }
    }
  }

  Future<void> _accept(Stream<List<int>> stream, String name) async {
    // The picker can return an unknown length and a local file can grow.
    final bufferBytes = BytesBuilder(copy: false);
    await for (final chunk in stream) {
      if (chunk.isEmpty) continue;
      validateInputLength(bufferBytes.length + chunk.length);
      bufferBytes.add(chunk);
    }
    final bytes = bufferBytes.takeBytes();
    validateInputLength(bytes.length);
    final buffer = await ui.ImmutableBuffer.fromUint8List(bytes);
    ui.ImageDescriptor? descriptor;
    try {
      try {
        descriptor = await ui.ImageDescriptor.encoded(buffer);
      } catch (_) {
        throw const ImageConversionException(
          '画像を読み込めません。ファイルが壊れていないか確認してください。',
        );
      }
      final width = descriptor.width, height = descriptor.height;
      if (width > 8192 || height > 8192 || width * height > 16777216) {
        throw const ImageConversionException('画像上限は各辺8192px・合計16メガピクセルです。');
      }
      if (!mounted) return;
      _change(() {
        _previewController.value = Matrix4.identity();
        _evict(_source);
        _source = bytes;
        _name = name.split(RegExp(r'[/\\]')).last;
        _width = width;
        _height = height;
      });
      _revealPreview();
    } finally {
      descriptor?.dispose();
      buffer.dispose();
    }
  }

  Future<void> _loadPath(String path) => _guard('画像を読み込み中', () async {
    if (!RegExp(r'\.(png|jpe?g|webp)$', caseSensitive: false).hasMatch(path)) {
      throw const ImageConversionException('PNG・JPEG・WebP画像を選んでください。');
    }
    final file = File(path);
    validateInputLength(await file.length());
    await _accept(file.openRead(), path);
  });

  Future<void> _pick() => _guard('画像を読み込み中', () async {
    final file = await FilePicker.pickFile(
      type: FileType.custom,
      allowedExtensions: ['png', 'jpg', 'jpeg', 'webp'],
    );
    if (file == null) return;
    validateInputLength(await file.length());
    await _accept(file.readAsByteStream(), file.name);
  });

  Future<void> _convert() => _guard('画像を変換中', () async {
    final width = _manual ? int.tryParse(_gridController.text) : null;
    if (_manual && (width == null || width < 1 || width > _width)) {
      throw ImageConversionException('横のドット数は1〜$_widthの整数で指定してください。');
    }
    final result = await convertImage(
      _source!,
      ConversionSettings(
        outputMode: _outputMode,
        gridWidth: width,
        colors: _colors == 0 ? null : _colors,
        smoothing: _smoothing,
        edgeProtection: _edge,
        shapeProtection: _shape,
        median: _median,
        removeBackground: _removeBackground,
        trim: _trim,
      ),
    );
    if (!mounted) return;
    setState(() => _setResult(result));
    _revealPreview();
  });

  Future<void> _save() => _guard('PNGを保存中', () async {
    final result = _result!;
    final uri = await FilePicker.saveFile(
      dialogTitle: 'PNGを保存',
      fileName: _outputName,
      mimeType: 'image/png',
      windowsOptions: const WindowsOptions(saveExtensions: ['png']),
      darwinOptions: const DarwinOptions(saveExtensions: ['png']),
      bytes: result.png,
    );
    if (uri != null && mounted) {
      ScaffoldMessenger.of(context)
          .showSnackBar(const SnackBar(content: Text('PNGを保存しました。')));
    }
  });

  @override
  Widget build(BuildContext context) => Scaffold(
    body: SafeArea(
      child: LayoutBuilder(
        builder: (context, constraints) {
          final wide = constraints.maxWidth >= 960;
          return Column(
            children: [
              _header(wide, constraints.maxWidth < 360),
              const Divider(),
              Expanded(
                child: wide
                    ? Row(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          Material(
                            color: _panel,
                            child: SizedBox(
                              width: 344,
                              child: SingleChildScrollView(
                                key: const Key('settingsScroll'),
                                padding: const EdgeInsets.fromLTRB(
                                  22,
                                  16,
                                  22,
                                  24,
                                ),
                                child: _settings(),
                              ),
                            ),
                          ),
                          const VerticalDivider(),
                          Expanded(
                            child: LayoutBuilder(
                              builder: (context, box) {
                                if (box.maxHeight >= 440) {
                                  return _workspace(true);
                                }
                                return SingleChildScrollView(
                                  child: SizedBox(
                                    height: 440,
                                    child: _workspace(true),
                                  ),
                                );
                              },
                            ),
                          ),
                        ],
                      )
                    : SingleChildScrollView(
                        controller: _scroll,
                        key: const Key('workbenchScroll'),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            _workspace(false),
                            Material(
                              color: _panel,
                              child: Padding(
                                padding: const EdgeInsets.fromLTRB(
                                  18,
                                  10,
                                  18,
                                  24,
                                ),
                                child: _settings(),
                              ),
                            ),
                          ],
                        ),
                      ),
              ),
              if (!wide) ...[
                const Divider(),
                Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 14,
                    vertical: 10,
                  ),
                  child: _actions(false),
                ),
              ],
            ],
          );
        },
      ),
    ),
  );

  Widget _header(bool wide, bool compact) => Material(
    color: _panel,
    child: Padding(
      padding: EdgeInsets.symmetric(
        horizontal: wide ? 22 : 14,
        vertical: wide ? 10 : 6,
      ),
      child: Row(
        children: [
          Image.asset(
            'assets/branding/pixelstrict-mark.png',
            width: 32,
            height: 32,
            filterQuality: FilterQuality.none,
            excludeFromSemantics: true,
          ),
          const SizedBox(width: 10),
          const Text(
            'PixelStrict',
            style: TextStyle(
              fontSize: 21,
              fontWeight: FontWeight.w700,
              letterSpacing: -0.5,
            ),
          ),
          const SizedBox(width: 10),
          Expanded(
            child: FutureBuilder<String>(
              future: _version,
              builder: (context, snapshot) => Text(
                snapshot.hasData ? 'v${snapshot.data}' : '',
                key: const Key('appVersion'),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: _caption,
              ),
            ),
          ),
          if (_source != null && compact)
            IconButton(
              tooltip: '画像を変更',
              onPressed: _busy ? null : _pick,
              icon: const Icon(Icons.folder_open_rounded),
            )
          else if (_source != null)
            TextButton.icon(
              onPressed: _busy ? null : _pick,
              icon: const Icon(Icons.folder_open_rounded, size: 19),
              label: const Text('画像を変更'),
              style: TextButton.styleFrom(foregroundColor: _ink),
            ),
          if (wide) ...[
            if (_source != null)
              const SizedBox(height: 24, child: VerticalDivider(width: 36)),
            _actions(true),
          ],
        ],
      ),
    ),
  );

  Widget _actions(bool wide) {
    final convert = FilledButton.icon(
      key: const Key('convert'),
      onPressed: _source == null || _busy ? null : _convert,
      icon: const Icon(Icons.auto_fix_high, size: 18),
      label: Text(_busy ? '処理中…' : '画像を変換'),
      style: _result == null
          ? null
          : FilledButton.styleFrom(
              backgroundColor: _selected,
              foregroundColor: _accent,
            ),
    );
    final save = OutlinedButton.icon(
      key: const Key('save'),
      onPressed: _result == null || _busy ? null : _save,
      icon: const Icon(Icons.file_download_outlined, size: 20),
      label: const Text('PNGを保存'),
      style: _result == null
          ? null
          : OutlinedButton.styleFrom(
              foregroundColor: _background,
              backgroundColor: _accent,
              side: BorderSide.none,
            ),
    );
    return Row(
      key: const Key('fixedActions'),
      mainAxisSize: MainAxisSize.min,
      children: [
        if (wide) convert else Expanded(child: convert),
        const SizedBox(width: 10),
        if (wide) save else Expanded(child: save),
      ],
    );
  }

  Widget _workspace(bool wide) {
    final content = Padding(
      padding: EdgeInsets.fromLTRB(
        wide ? 24 : 14,
        _source == null && wide ? 24 : 10,
        wide ? 24 : 14,
        wide ? 22 : 14,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (_error != null)
            Semantics(
              liveRegion: true,
              child: Padding(
                padding: const EdgeInsets.only(bottom: 8),
                child: Text(
                  _error!,
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            ),
          if (_busy)
            Semantics(
              liveRegion: true,
              child: Column(
                children: [
                  Text(_activity, style: _caption),
                  const SizedBox(height: 6),
                  const LinearProgressIndicator(minHeight: 2),
                ],
              ),
            ),
          if (_source == null) ...[
            if (wide)
              Expanded(child: _dropArea())
            else
              SizedBox(height: 300, child: _dropArea()),
          ] else ...[
            _toolbar(),
            const SizedBox(height: 10),
            if (wide)
              Expanded(child: _previews())
            else
              SizedBox(
                height: (MediaQuery.sizeOf(context).height * .38).clamp(
                  228.0,
                  390.0,
                ),
                child: _previews(),
              ),
            if (_result case final result?) _ResultInfo(result),
          ],
        ],
      ),
    );
    if (!(Platform.isWindows || Platform.isMacOS)) return content;
    return DropTarget(
      enable: !_busy,
      onDragEntered: (_) => setState(() => _dragging = true),
      onDragExited: (_) => setState(() => _dragging = false),
      onDragDone: (detail) {
        setState(() => _dragging = false);
        if (detail.files.isNotEmpty) _loadPath(detail.files.first.path);
      },
      child: DecoratedBox(
        position: DecorationPosition.foreground,
        decoration: BoxDecoration(
          border: _dragging ? Border.all(color: _accent, width: 2) : null,
        ),
        child: content,
      ),
    );
  }

  void _switchPreview(bool after) => setState(() => _showAfter = after);
}
