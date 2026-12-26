import 'dart:convert';
import 'dart:ffi';
import 'dart:isolate';
import 'dart:typed_data';

import 'native_bindings.dart' as native;

const maxInputBytes = 64 * 1024 * 1024;
const _inputSizeError = '画像のファイルサイズは1バイト以上、64 MiB以下にしてください。';

enum OutputMode {
  preserve('元のサイズを維持'),
  logical('1ドット＝1px');

  const OutputMode(this.label);
  final String label;
}

// Only these localized messages are shown verbatim by the UI.
class ImageConversionException extends FormatException {
  const ImageConversionException(super.message);
}

void validateInputLength(int? length) {
  if (length != null && (length < 1 || length > maxInputBytes)) {
    throw const ImageConversionException(_inputSizeError);
  }
}

String _nativeErrorMessage(String message) {
  if (message.startsWith('Preserve output requires')) {
    return 'このドット数では元のサイズを維持できません。'
        '横のドット数を変えるか、出力サイズで「${OutputMode.logical.label}」を選んでください。';
  }
  if (message.startsWith('No valid grid candidates')) {
    return '元のサイズを維持するとドット数の上限を超えます。'
        '出力サイズで「${OutputMode.logical.label}」を選んでください。';
  }
  if (message.startsWith('Output exceeds')) {
    final limit = RegExp(r'\d+').firstMatch(message)?.group(0);
    return 'ドットの総数が上限${limit == null ? '' : '（$limit）'}を超えています。'
        '横のドット数を減らしてください。';
  }
  if (message.startsWith('Not enough memory')) {
    return 'メモリが不足しています。横のドット数を減らすか、小さい画像を選んでください。';
  }
  if (message.startsWith('Grid width must')) {
    return '横のドット数は1以上、元画像の幅以下の整数で指定してください。';
  }
  if (message.startsWith('Colors must')) return '色数の上限は自動・16・24・32から選んでください。';
  if (message.startsWith('Strength must')) return '強さは弱・中・強から選んでください。';
  if (message.startsWith('Image limit:')) return '画像上限は各辺8192px・合計16メガピクセルです。';
  if (message.startsWith('Input must')) return _inputSizeError;
  if (message.startsWith('Supported formats:')) {
    return 'PNG・JPEG・WebP画像を選んでください。';
  }
  if (message.startsWith('Invalid image:') ||
      message.startsWith('Decode failed:')) {
    return '画像を読み込めません。ファイルが壊れていないか確認してください。';
  }
  if (message.startsWith('Invalid settings:')) return '変換設定を確認して、もう一度変換してください。';
  return '画像を変換できませんでした。画像と設定を確認して、もう一度お試しください。';
}

class ConversionSettings {
  const ConversionSettings({
    this.outputMode = OutputMode.preserve,
    this.gridWidth,
    this.colors,
    this.smoothing = 2,
    this.edgeProtection = 2,
    this.shapeProtection = 2,
    this.median = false,
    this.removeBackground = false,
    this.trim = false,
  });
  final OutputMode outputMode;
  final int? gridWidth;
  final int? colors;
  final int smoothing;
  final int edgeProtection;
  final int shapeProtection;
  final bool median;
  final bool removeBackground;
  final bool trim;
  Map<String, Object?> toJson() => {
    'output_mode': outputMode.name,
    'grid_width': gridWidth,
    'colors': colors,
    'smoothing': smoothing,
    'edge_protection': edgeProtection,
    'shape_protection': shapeProtection,
    'median': median,
    'remove_background': removeBackground,
    'trim': trim,
  };
}

class ConversionResult {
  const ConversionResult(this.png, this.report);
  final Uint8List png;
  final Map<String, dynamic> report;
  int get width => report['output_width'] as int;
  int get height => report['output_height'] as int;
  int get gridWidth => width ~/ cellPitch;
  int get gridHeight => height ~/ cellPitch;
  int get cellPitch => report['cell_pitch'] as int;
  int get colorCount => (report['palette'] as List).length;
  double get milliseconds => (report['processing_ms'] as num).toDouble();
}

Future<ConversionResult> convertImage(
  Uint8List bytes,
  ConversionSettings settings,
) async {
  validateInputLength(bytes.length);
  final transferred = TransferableTypedData.fromList([bytes]);
  final json = jsonEncode(settings.toJson());
  return Isolate.run(
    () => _convert(transferred.materialize().asUint8List(), json),
  );
}

ConversionResult _convert(Uint8List bytes, String settings) {
  final json = utf8.encode(settings);
  final input = native.allocate(bytes.length);
  final options = native.allocate(json.length);
  Pointer<Void> result = nullptr;
  try {
    if (input == nullptr || options == nullptr) {
      throw const ImageConversionException('画像バッファを確保できません。');
    }
    input.asTypedList(bytes.length).setAll(0, bytes);
    options.asTypedList(json.length).setAll(0, json);
    result = native.convertNative(input, bytes.length, options, json.length);
    if (result == nullptr) {
      throw const ImageConversionException('変換結果を取得できません。');
    }
    final report = jsonDecode(
      utf8.decode(
        native.resultJson(result).asTypedList(native.resultJsonLength(result)),
      ),
    ) as Map<String, dynamic>;
    if (report.containsKey('error')) {
      throw ImageConversionException(
        _nativeErrorMessage(report['error'] as String),
      );
    }
    final png = Uint8List.fromList(
      native.resultPng(result).asTypedList(native.resultPngLength(result)),
    );
    return ConversionResult(png, report);
  } finally {
    if (result != nullptr) native.freeResult(result);
    native.deallocate(input, bytes.length);
    native.deallocate(options, json.length);
  }
}
