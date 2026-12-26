part of 'main.dart';

extension _EmptyState on _WorkbenchState {
  Widget _dropArea() => DecoratedBox(
    decoration: BoxDecoration(
      color: _dragging ? _selected : const Color(0xff15181a),
      borderRadius: const BorderRadius.all(Radius.circular(14)),
      border: Border.all(color: _dragging ? _accent : _line),
    ),
    child: CustomPaint(
      painter: const _Dots(),
      child: LayoutBuilder(
        builder: (context, box) {
          final large = box.maxHeight >= 480;
          final canDrop = Platform.isWindows || Platform.isMacOS;
          return Center(
            child: SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Image.asset(
                    'assets/branding/island.png',
                    width: large ? 240 : 180,
                    height: large ? 160 : 120,
                    fit: BoxFit.contain,
                    filterQuality: FilterQuality.none,
                    excludeFromSemantics: true,
                  ),
                  SizedBox(height: large ? 22 : 10),
                  Text(
                    canDrop ? '画像をここにドロップ' : 'ドット絵に変換する画像を選択',
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      fontSize: large ? 22 : 17,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                  const SizedBox(height: 10),
                  const Text(
                    'PNG・JPEG・WebP  /  最大16メガピクセル',
                    textAlign: TextAlign.center,
                    style: _caption,
                  ),
                  SizedBox(height: large ? 26 : 16),
                  FilledButton.icon(
                    onPressed: _busy ? null : _pick,
                    icon: const Icon(
                      Icons.add_photo_alternate_outlined,
                      size: 19,
                    ),
                    label: const Text('画像を選択'),
                    style: FilledButton.styleFrom(
                      minimumSize: const Size(162, 48),
                    ),
                  ),
                ],
              ),
            ),
          );
        },
      ),
    ),
  );
}

class _Dots extends CustomPainter {
  const _Dots();

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()..color = const Color(0xff303538);
    for (double y = 16; y < size.height - 8; y += 24) {
      for (double x = 16; x < size.width - 8; x += 24) {
        canvas.drawCircle(Offset(x, y), .9, paint);
      }
    }
  }

  @override
  bool shouldRepaint(_Dots oldDelegate) => false;
}
