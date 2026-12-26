part of 'main.dart';

String _dotSize(int pitch) => pitch == 1 ? '1ドット＝1px' : '1ドット＝${pitch}px四方';

extension _PreviewTools on _WorkbenchState {
  void _zoom(double factor) {
    final size = _viewerKey.currentContext?.size;
    if (size == null) return;
    final current = _previewController.value.getMaxScaleOnAxis();
    final next = (current * factor).clamp(1.0, 32.0);
    if (next == current) return;
    // Keep the point under the center fixed, clamping at the image edges.
    final center = size.center(Offset.zero);
    final point = _previewController.toScene(center);
    final origin = center - point * next;
    _previewController.value = Matrix4.identity()
      ..translateByDouble(
        origin.dx.clamp(size.width * (1 - next), 0.0),
        origin.dy.clamp(size.height * (1 - next), 0.0),
        0,
        1,
      )
      ..scaleByDouble(next, next, 1, 1);
  }

  Widget _toolbar() => Row(
    children: [
      const Icon(Icons.image_outlined, color: _muted, size: 18),
      const SizedBox(width: 9),
      Expanded(
        child: Tooltip(
          message: _name,
          child: Text(
            _name,
            style: _label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
        ),
      ),
      ValueListenableBuilder(
        valueListenable: _previewController,
        builder: (context, matrix, _) {
          final scale = matrix.getMaxScaleOnAxis();
          return Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              IconButton(
                tooltip: '縮小',
                onPressed: scale > 1 ? () => _zoom(.5) : null,
                icon: const Icon(Icons.remove, size: 18),
              ),
              SizedBox(
                width: 50,
                child: Text(
                  '${scale.toStringAsFixed(1)}倍',
                  textAlign: TextAlign.center,
                  style: _caption,
                ),
              ),
              IconButton(
                tooltip: '拡大',
                onPressed: scale < 32 ? () => _zoom(2) : null,
                icon: const Icon(Icons.add, size: 18),
              ),
              const SizedBox(height: 18, child: VerticalDivider(width: 9)),
              IconButton(
                key: const Key('fitPreview'),
                tooltip: '全体を表示',
                onPressed: scale > 1
                    ? () => _previewController.value = Matrix4.identity()
                    : null,
                icon: const Icon(Icons.fit_screen_outlined, size: 21),
              ),
            ],
          );
        },
      ),
    ],
  );

  Widget _previews() => LayoutBuilder(
    builder: (context, box) {
      final single = box.maxWidth < 540;
      Widget pane(bool after) {
        final result = _result;
        final bytes = after ? result?.png : _source;
        final title = after ? '変換後' : '変換前';
        final size = after
            ? (result == null
                  ? '変換待ち'
                  : '${result.width} × ${result.height} px')
            : '$_width × $_height px';
        return Container(
          clipBehavior: Clip.antiAlias,
          decoration: BoxDecoration(
            color: _panel,
            border: Border.all(color: _line),
            borderRadius: _corners,
          ),
          child: Column(
            children: [
              Padding(
                padding: EdgeInsets.symmetric(
                  horizontal: single ? 8 : 16,
                  vertical: single ? 6 : 13,
                ),
                child: Row(
                  children: [
                    if (single)
                      SizedBox(
                        width: 144,
                        child: SegmentedButton<bool>(
                          key: const Key('previewMode'),
                          showSelectedIcon: false,
                          segments: [
                            const ButtonSegment(
                              value: false,
                              label: Text('変換前'),
                            ),
                            ButtonSegment(
                              value: true,
                              enabled: result != null,
                              label: const Text('変換後'),
                            ),
                          ],
                          selected: {after},
                          onSelectionChanged: (v) => _switchPreview(v.first),
                        ),
                      )
                    else ...[
                      Icon(
                        after ? Icons.auto_fix_high : Icons.photo_outlined,
                        size: 17,
                        color: after ? _accent : _muted,
                      ),
                      const SizedBox(width: 8),
                      Text(
                        title,
                        style: _label.copyWith(color: after ? _accent : _ink),
                      ),
                    ],
                    const SizedBox(width: 6),
                    Expanded(
                      child: Tooltip(
                        message: after ? _outputName : _name,
                        child: Text(
                          size,
                          textAlign: TextAlign.end,
                          style: _caption,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              const Divider(),
              Expanded(
                child: ClipRect(
                  child: CustomPaint(
                    painter: const _Checkerboard(),
                    child: SizedBox.expand(
                      child: bytes == null
                          ? const Center(
                              child: Text(
                                '変換した画像がここに表示されます',
                                textAlign: TextAlign.center,
                                style: _caption,
                              ),
                            )
                          : InteractiveViewer(
                              key: single || !after ? _viewerKey : null,
                              transformationController: _previewController,
                              minScale: 1,
                              maxScale: 32,
                              child: Center(
                                child: Image.memory(
                                  bytes,
                                  width: double.infinity,
                                  height: double.infinity,
                                  fit: BoxFit.contain,
                                  filterQuality: FilterQuality.none,
                                  isAntiAlias: false,
                                  semanticLabel:
                                      '$title ${after ? _outputName : _name}',
                                  errorBuilder: (_, _, _) =>
                                      const Text('プレビューを表示できません'),
                                ),
                              ),
                            ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        );
      }

      if (single) return pane(_showAfter && _result != null);
      return Row(
        children: [
          Expanded(child: pane(false)),
          const SizedBox(width: 16),
          Expanded(child: pane(true)),
        ],
      );
    },
  );
}

class _ResultInfo extends StatelessWidget {
  const _ResultInfo(this.result);
  final ConversionResult result;

  Widget _palette() => Padding(
    padding: const EdgeInsets.only(left: 10),
    child: ClipRRect(
      borderRadius: BorderRadius.circular(4),
      child: CustomPaint(
        painter: const _Checkerboard(4),
        child: SizedBox(
          height: 16,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (final rgba in result.report['palette'] as List)
                Expanded(
                  child: ColoredBox(
                    color: Color.fromARGB(rgba[3], rgba[0], rgba[1], rgba[2]),
                  ),
                ),
            ],
          ),
        ),
      ),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final grid = result.report['grid'] as Map;
    final before = '${grid['width']} × ${grid['height']}';
    final after = '${result.gridWidth} × ${result.gridHeight}';
    return Padding(
      key: const Key('resultInfo'),
      padding: const EdgeInsets.only(top: 16),
      child: LayoutBuilder(
        builder: (context, box) {
          final columns = box.maxWidth >= 680 ? 4 : 2;
          final width = (box.maxWidth - (columns - 1) * 12) / columns;
          Widget stat(String name, String value, {Widget? extra}) => SizedBox(
            width: width,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(name, style: _caption),
                const SizedBox(height: 5),
                Row(
                  children: [
                    Flexible(child: Text(value, style: _label)),
                    ?extra,
                  ],
                ),
              ],
            ),
          );
          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Wrap(
                spacing: 12,
                runSpacing: 12,
                children: [
                  stat('ドット数', before == after ? after : '$before → $after'),
                  stat(
                    '1ドットの大きさ',
                    '${result.cellPitch} × ${result.cellPitch} px',
                  ),
                  stat(
                    '使用色',
                    '${result.colorCount}色',
                    extra: Expanded(child: _palette()),
                  ),
                  stat(
                    '処理時間',
                    '${result.milliseconds.toStringAsFixed(0)}ミリ秒',
                    extra: Text(
                      '  ·  ${(result.report['candidates'] as List).length}候補',
                      style: _caption,
                    ),
                  ),
                ],
              ),
              if (result.report['background_pixels_removed'] == 0)
                const Padding(
                  padding: EdgeInsets.only(top: 8),
                  child: Text(
                    '画像の端に単色の背景が見つからなかったため、背景を残しました。',
                    style: _caption,
                  ),
                ),
            ],
          );
        },
      ),
    );
  }
}

class _Checkerboard extends CustomPainter {
  const _Checkerboard([this.unit = 14]);
  final int unit;
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(
      Offset.zero & size,
      Paint()..color = const Color(0xff171a1c),
    );
    final paint = Paint()..color = const Color(0xff232729);
    final d = unit.toDouble();
    for (var y = 0; y < size.height; y += unit) {
      for (
        var x = (y ~/ unit).isEven ? 0 : unit;
        x < size.width;
        x += 2 * unit
      ) {
        canvas.drawRect(Rect.fromLTWH(x.toDouble(), y.toDouble(), d, d), paint);
      }
    }
  }

  @override
  bool shouldRepaint(_Checkerboard oldDelegate) => oldDelegate.unit != unit;
}
