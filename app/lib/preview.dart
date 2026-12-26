part of 'main.dart';

class _Preview extends StatelessWidget {
  const _Preview({
    required this.controller,
    required this.title,
    required this.subtitle,
    required this.bytes,
    required this.name,
    this.accent = false,
  });
  final String title, subtitle, name;
  final TransformationController controller;
  final Uint8List? bytes;
  final bool accent;
  @override
  Widget build(BuildContext context) => Container(
    clipBehavior: Clip.antiAlias,
    decoration: BoxDecoration(
      border: Border.all(color: _line),
      borderRadius: BorderRadius.circular(10),
    ),
    child: Column(
      children: [
        Container(
          color: _panel,
          padding: const EdgeInsets.all(14),
          child: Row(
            children: [
              Text(
                title,
                style: TextStyle(
                  fontSize: 11,
                  letterSpacing: 1.5,
                  fontWeight: FontWeight.bold,
                  color: accent ? _accent : _muted,
                ),
              ),
              const Spacer(),
              Text(
                subtitle,
                style: const TextStyle(fontSize: 11, color: _muted),
              ),
            ],
          ),
        ),
        Expanded(
          child: CustomPaint(
            painter: _Checkerboard(),
            child: SizedBox.expand(
              child: bytes == null
                  ? const Center(
                      child: Text(
                        '変換すると、ここに表示されます',
                        textAlign: TextAlign.center,
                        style: TextStyle(color: _muted, fontSize: 12),
                      ),
                    )
                  : InteractiveViewer(
                      key: ValueKey(bytes),
                      transformationController: controller,
                      minScale: 1,
                      maxScale: 32,
                      child: Center(
                        child: Image.memory(
                          bytes!,
                          width: double.infinity,
                          height: double.infinity,
                          fit: BoxFit.contain,
                          filterQuality: FilterQuality.none,
                          isAntiAlias: false,
                          semanticLabel: '$title $name',
                          errorBuilder: (_, _, _) =>
                              const Text('プレビューを表示できません'),
                        ),
                      ),
                    ),
            ),
          ),
        ),
        Container(
          width: double.infinity,
          color: _panel,
          padding: const EdgeInsets.all(12),
          child: Text(
            name,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(color: _muted, fontSize: 10),
          ),
        ),
      ],
    ),
  );
}

class _Checkerboard extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(
      Offset.zero & size,
      Paint()..color = const Color(0xff171c1b),
    );
    final paint = Paint()..color = const Color(0xff202625);
    for (var y = 0; y < size.height; y += 16) {
      for (var x = (y ~/ 16).isEven ? 0 : 16; x < size.width; x += 32) {
        canvas.drawRect(
          Rect.fromLTWH(x.toDouble(), y.toDouble(), 16, 16),
          paint,
        );
      }
    }
  }

  @override
  bool shouldRepaint(_Checkerboard oldDelegate) => false;
}
