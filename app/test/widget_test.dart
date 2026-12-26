import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelstrict/main.dart';
import 'package:pixelstrict/converter.dart';

void main() {
  final manifest = File('pubspec.yaml').readAsStringSync();
  final version = RegExp(
    r'^version:\s*(\S+)',
    multiLine: true,
  ).firstMatch(manifest)!.group(1)!;
  // Asset futures must not retain the previous widget test's fake-async zone.
  setUp(rootBundle.clear);
  testWidgets('Unsupported paths show Japanese messages', (tester) async {
    await tester.pumpWidget(
      const PixelStrictApp(initialPath: 'unsupported.txt'),
    );
    await tester.pumpAndSettle();
    expect(find.text('PNG・JPEG・WebP画像を選んでください。'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });
  testWidgets(
    'Empty workbench disables conversion and save at mobile and desktop sizes',
    (tester) async {
      for (final size in [
        const Size(320, 640),
        const Size(390, 844),
        const Size(768, 1024),
        const Size(1280, 800),
        const Size(1280, 600),
        const Size(1024, 360),
      ]) {
        await tester.binding.setSurfaceSize(size);
        await tester.pumpWidget(const PixelStrictApp());
        await tester.pumpAndSettle();
        expect(find.text('PixelStrict'), findsOneWidget);
        expect(
          tester.widget<Text>(find.byKey(const Key('appVersion'))).data,
          'v$version',
        );
        final convertPosition = tester.getRect(
          find.byKey(const Key('convert')),
        );
        final savePosition = tester.getRect(find.byKey(const Key('save')));
        expect(convertPosition.top, greaterThanOrEqualTo(0));
        expect(savePosition.bottom, lessThanOrEqualTo(size.height));
        final shape = find.byKey(const Key('shapeProtection'));
        expect(tester.widget<SegmentedButton<int>>(shape).selected, {2});
        final controls = find.byType(SegmentedButton<int>);
        final gaps = [
          for (var i = 1; i < 3; i++)
            tester.getTopLeft(controls.at(i + 1)).dy -
                tester.getBottomLeft(controls.at(i)).dy,
        ];
        expect(gaps.first, greaterThanOrEqualTo(12));
        expect(gaps.last, closeTo(gaps.first, 0.1));
        await tester.ensureVisible(shape);
        await tester.tap(find.descendant(of: shape, matching: find.text('強')));
        await tester.pumpAndSettle();
        expect(tester.widget<SegmentedButton<int>>(shape).selected, {3});
        final output = find.byKey(const Key('outputMode'));
        expect(tester.widget<SegmentedButton<OutputMode>>(output).selected, {
          OutputMode.preserve,
        });
        expect(find.text('元のサイズを維持'), findsOneWidget);
        expect(find.text('元画像と同じ幅と高さで保存します'), findsOneWidget);
        await tester.ensureVisible(output);
        await tester.tap(find.text('1ドット＝1px'));
        await tester.pumpAndSettle();
        expect(tester.widget<SegmentedButton<OutputMode>>(output).selected, {
          OutputMode.logical,
        });
        expect(find.text('32 × 32 ドットなら、32 × 32 pxで保存します'), findsOneWidget);
        expect(
          tester
              .widget<FilledButton>(find.byKey(const Key('convert')))
              .onPressed,
          isNull,
        );
        expect(
          tester.getRect(find.byKey(const Key('convert'))),
          convertPosition,
        );
        expect(tester.getRect(find.byKey(const Key('save'))), savePosition);
        expect(
          tester
              .widget<OutlinedButton>(find.byKey(const Key('save')))
              .onPressed,
          isNull,
        );
        final reset = find.byKey(const Key('resetSettings'));
        await tester.ensureVisible(reset);
        await tester.tap(reset);
        await tester.pumpAndSettle();
        expect(tester.widget<SegmentedButton<int>>(shape).selected, {2});
        expect(tester.widget<SegmentedButton<OutputMode>>(output).selected, {
          OutputMode.preserve,
        });
        expect(tester.takeException(), isNull);
        await tester.pumpWidget(const SizedBox.shrink());
      }
      await tester.binding.setSurfaceSize(null);
    },
  );
}
