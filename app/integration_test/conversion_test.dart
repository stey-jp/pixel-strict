import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelstrict/main.dart';
import 'package:pixelstrict/converter.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  final convertButton = find.byKey(const Key('convert'));
  final saveButton = find.byKey(const Key('save'));
  final resultInfo = find.byKey(const Key('resultInfo'));

  Future<void> waitFor(WidgetTester tester, Finder target) async {
    for (var i = 0; i < 300 && target.evaluate().isEmpty; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(target, findsOneWidget);
    await tester.pumpAndSettle();
  }

  Future<void> ready(WidgetTester tester) async {
    await waitFor(tester, find.byType(InteractiveViewer));
    expect(tester.widget<FilledButton>(convertButton).onPressed, isNotNull);
  }

  Future<void> convert(WidgetTester tester) async {
    await tester.ensureVisible(convertButton);
    await tester.tap(convertButton);
    await waitFor(tester, resultInfo);
  }

  testWidgets(
    'Windows converts over FFI, synchronizes previews, and invalidates stale output',
    (tester) async {
      final path = const String.fromEnvironment('SAMPLE_PATH');
      expect(
        path,
        isNotEmpty,
        reason: 'Pass --dart-define=SAMPLE_PATH=/absolute/house-pseudo.png',
      );
      await tester.pumpWidget(PixelStrictApp(initialPath: path));
      await ready(tester);
      expect(find.text('house-pseudo.png'), findsOneWidget);
      expect(find.text('変換前'), findsOneWidget);
      expect(find.text('変換後'), findsOneWidget);
      final viewers = find.byType(InteractiveViewer);
      Future<void> zoom(int index) async {
        await tester.ensureVisible(viewers.at(index));
        await tester.sendEventToBinding(
          PointerScrollEvent(
            position: tester.getCenter(viewers.at(index)),
            scrollDelta: const Offset(0, -160),
          ),
        );
        await tester.pumpAndSettle();
      }

      await zoom(0);
      final viewController = tester
          .widget<InteractiveViewer>(viewers.first)
          .transformationController!;
      final beforeConversion = viewController.value.clone();
      expect(beforeConversion.getMaxScaleOnAxis(), greaterThan(1));
      void expectInvalidated() {
        expect(resultInfo, findsNothing);
        expect(tester.widget<OutlinedButton>(saveButton).onPressed, isNull);
      }

      await convert(tester);
      expect(find.text('192 × 192 px'), findsNWidgets(2));
      expect(find.text('32 × 32'), findsOneWidget);
      expect(find.text('6 × 6 px'), findsOneWidget);
      expect(find.textContaining(RegExp(r'^\d+色$')), findsOneWidget);
      expect(find.textContaining(RegExp(r'^\d+ミリ秒$')), findsOneWidget);
      expect(tester.widget<OutlinedButton>(saveButton).onPressed, isNotNull);
      // Resetting unchanged settings must never discard a valid conversion.
      final reset = find.byKey(const Key('resetSettings'));
      expect(tester.widget<TextButton>(reset).onPressed, isNull);
      final previews = find.byWidgetPredicate(
        (widget) => widget is Image && widget.image is MemoryImage,
      );
      expect(previews, findsNWidgets(2));
      expect(tester.getSize(previews.at(0)).width, greaterThan(200));
      expect(
        tester.getSize(previews.at(1)).width,
        tester.getSize(previews.at(0)).width,
      );
      void expectLinkedPreviews() {
        final transforms = [
          for (var i = 0; i < 2; i++)
            tester
                .renderObject<RenderBox>(previews.at(i))
                .getTransformTo(tester.renderObject<RenderBox>(viewers.at(i))),
        ];
        for (var i = 0; i < 16; i++) {
          expect(
            transforms[0].storage[i],
            closeTo(transforms[1].storage[i], 1e-8),
          );
        }
        expect(transforms[0].getMaxScaleOnAxis(), greaterThan(1));
      }

      // A freshly converted image inherits the zoom chosen on the source.
      expect(
        viewController.value.storage,
        orderedEquals(beforeConversion.storage),
      );
      expectLinkedPreviews();
      for (final index in [1, 0]) {
        final oldScale = viewController.value.getMaxScaleOnAxis();
        await zoom(index);
        expect(viewController.value.getMaxScaleOnAxis(), greaterThan(oldScale));
        expectLinkedPreviews();
        final oldTranslation = viewController.value.getTranslation();
        await tester.drag(viewers.at(index), const Offset(35, 25));
        await tester.pumpAndSettle();
        expect(
          viewController.value.getTranslation().x,
          greaterThan(oldTranslation.x),
        );
        expect(
          viewController.value.getTranslation().y,
          greaterThan(oldTranslation.y),
        );
        expectLinkedPreviews();
      }
      final source = await File(path).readAsBytes();
      final a = await convertImage(
        source,
        const ConversionSettings(gridWidth: 32),
      );
      Future<void> expectPngSize(Uint8List png, int width, int height) async {
        final buffer = await ui.ImmutableBuffer.fromUint8List(png);
        final descriptor = await ui.ImageDescriptor.encoded(buffer);
        try {
          expect(descriptor.width, width);
          expect(descriptor.height, height);
        } finally {
          descriptor.dispose();
          buffer.dispose();
        }
      }

      expect(a.width, 192);
      expect(a.height, 192);
      expect(a.gridWidth, 32);
      expect(a.gridHeight, 32);
      expect(a.cellPitch, 6);
      expect(a.report['output_mode'], 'preserve');
      expect(a.report['options']['shape_protection'], 2);
      expect(a.report['classes'], hasLength(5));
      expect(a.report['silhouette_count'], greaterThan(0));
      expect(a.report['shape_score'], inInclusiveRange(0, 1));
      for (final candidate in a.report['candidates'] as List) {
        expect(
          candidate['metrics']['line_width_retention'],
          inInclusiveRange(0, 1),
        );
      }
      final protected = await convertImage(
        source,
        const ConversionSettings(gridWidth: 32, shapeProtection: 3),
      );
      expect(protected.report['options']['shape_protection'], 3);
      await expectPngSize(protected.png, 192, 192);
      await expectPngSize(a.png, a.width, a.height);
      final logical = await convertImage(
        source,
        const ConversionSettings(gridWidth: 32, outputMode: OutputMode.logical),
      );
      expect(logical.width, 32);
      expect(logical.height, 32);
      expect(logical.cellPitch, 1);
      expect(logical.report['output_mode'], 'logical');
      await expectPngSize(logical.png, logical.width, logical.height);
      await expectLater(
        convertImage(source, const ConversionSettings(gridWidth: 31)),
        throwsA(isA<FormatException>()),
      );
      final beforeModeChange = viewController.value.clone();
      final shape = find.byKey(const Key('shapeProtection'));
      await tester.ensureVisible(shape);
      await tester.tap(find.descendant(of: shape, matching: find.text('強')));
      await tester.pumpAndSettle();
      expectInvalidated();
      await convert(tester);
      expect(
        viewController.value.storage,
        orderedEquals(beforeModeChange.storage),
      );
      final output = find.byKey(const Key('outputMode'));
      await tester.ensureVisible(output);
      await tester.tap(find.text('1ドット＝1px').last);
      await tester.pumpAndSettle();
      expectInvalidated();
      await convert(tester);
      expect(find.text('32 × 32 px'), findsOneWidget);
      expect(
        viewController.value.storage,
        orderedEquals(beforeModeChange.storage),
      );
      expectLinkedPreviews();
      for (final label in ['背景を自動透過', '透明な余白をトリミング']) {
        final toggle = find.widgetWithText(SwitchListTile, label);
        expect(tester.widget<SwitchListTile>(toggle).value, isFalse);
        await tester.ensureVisible(toggle);
        await tester.tap(toggle);
        await tester.pumpAndSettle();
        expectInvalidated();
        await convert(tester);
        expect(tester.widget<SwitchListTile>(toggle).value, isTrue);
      }
      expect(find.text('32 × 27 px'), findsOneWidget);
      expect(find.text('32 × 32 → 32 × 27'), findsOneWidget);
      expect(find.text('1 × 1 px'), findsOneWidget);
      await tester.tap(find.byKey(const Key('fitPreview')));
      await tester.pumpAndSettle();
      expect(viewController.value, Matrix4.identity());
      await tester.tap(find.byTooltip('拡大'));
      await tester.pumpAndSettle();
      expect(viewController.value.getMaxScaleOnAxis(), 2);
      expectLinkedPreviews();
      await tester.tap(find.byTooltip('縮小'));
      await tester.pumpAndSettle();
      expect(viewController.value, Matrix4.identity());
      expect(find.text('余白を除いたドット数が保存サイズになります'), findsOneWidget);
      await tester.ensureVisible(find.text('手動'));
      await tester.tap(find.text('手動'));
      await tester.pump();
      expect(find.byKey(const Key('gridWidth')), findsOneWidget);
      expectInvalidated();
      await tester.ensureVisible(output);
      await tester.tap(find.text('元のサイズを維持').last);
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('gridWidth')), '32');
      await tester.pump();
      expect(find.text('32 × 32 ドット  ·  1ドット＝6px四方'), findsOneWidget);
      await tester.enterText(find.byKey(const Key('gridWidth')), '31');
      await tester.ensureVisible(convertButton);
      await tester.tap(convertButton);
      await waitFor(tester, find.textContaining('このドット数では元のサイズを維持できません。'));
      expectInvalidated();
      expect(tester.takeException(), isNull);
    },
  );
  testWidgets('Filesystem failures show Japanese messages', (tester) async {
    const message = 'ファイルにアクセスできません。ファイルの場所やアクセス権を確認してください。';
    await tester.pumpWidget(
      const PixelStrictApp(initialPath: 'missing-pixelstrict-review-image.png'),
    );
    await waitFor(tester, find.text(message));
    expect(find.textContaining('FileSystemException'), findsNothing);
    expect(tester.takeException(), isNull);
  });
  const previewPath = String.fromEnvironment('PREVIEW_PATH');
  if (previewPath.isNotEmpty) {
    testWidgets('Loaded image renders with fixed actions', (tester) async {
      final boundary = GlobalKey();
      await tester.pumpWidget(
        RepaintBoundary(
          key: boundary,
          child: const PixelStrictApp(initialPath: previewPath),
        ),
      );
      await ready(tester);
      await tester.ensureVisible(find.text('32'));
      await tester.tap(find.text('32'));
      await convert(tester);
      final convertRect = tester.getRect(convertButton);
      final saveRect = tester.getRect(saveButton);
      await tester.ensureVisible(find.byKey(const Key('shapeProtection')));
      await tester.pumpAndSettle();
      expect(tester.getRect(convertButton), convertRect);
      expect(tester.getRect(saveButton), saveRect);
      expect(tester.takeException(), isNull);
      const screenshot = String.fromEnvironment('SCREENSHOT_PATH');
      if (screenshot.isNotEmpty) {
        await tester.ensureVisible(find.byKey(const Key('outputMode')));
        await tester.pumpAndSettle();
        final image =
            await (boundary.currentContext!.findRenderObject()
                    as RenderRepaintBoundary)
                .toImage();
        try {
          final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
          await File(screenshot).writeAsBytes(bytes!.buffer.asUint8List());
        } finally {
          image.dispose();
        }
      }
    });
  }
}
