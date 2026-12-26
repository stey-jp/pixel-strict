part of 'main.dart';

extension _Settings on _WorkbenchState {
  bool get _canReset =>
      _outputMode != OutputMode.preserve ||
      _manual ||
      _gridController.text != '64' ||
      _colors != 0 ||
      _smoothing != 2 ||
      _edge != 2 ||
      _shape != 2 ||
      _removeBackground ||
      _trim ||
      _median;

  void _resetSettings() => _change(() {
    _outputMode = OutputMode.preserve;
    _gridController.text = '64';
    _colors = 0;
    _smoothing = _edge = _shape = 2;
    _manual = _removeBackground = _trim = _median = false;
  });

  Widget _settings() => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      _section(
        Icons.tune_rounded,
        '変換設定',
        action: TextButton.icon(
          key: const Key('resetSettings'),
          style: TextButton.styleFrom(
            foregroundColor: _muted,
            padding: const EdgeInsets.symmetric(horizontal: 6),
            textStyle: _caption,
          ),
          onPressed: !_busy && _canReset ? _resetSettings : null,
          icon: const Icon(Icons.restart_alt_rounded, size: 17),
          label: const Text('リセット'),
        ),
      ),
      const SizedBox(height: 16),
      const Text('出力サイズ', style: _label),
      const SizedBox(height: 8),
      _choices(
        _outputMode,
        {for (final mode in OutputMode.values) mode: mode.label},
        (mode) => _outputMode = mode,
        key: const Key('outputMode'),
      ),
      const SizedBox(height: 8),
      Text(_outputHint, style: _caption),
      const SizedBox(height: 16),
      _row(
        'ドット数',
        '自動では画像から縦横のドット数を推定します。手動では横のドット数を指定できます。',
        _choices(_manual, const {false: '自動', true: '手動'}, (v) => _manual = v),
      ),
      if (_manual)
        Padding(
          padding: const EdgeInsets.only(top: 16),
          child: TextField(
            key: const Key('gridWidth'),
            controller: _gridController,
            enabled: !_busy,
            keyboardType: TextInputType.number,
            inputFormatters: [FilteringTextInputFormatter.digitsOnly],
            decoration: InputDecoration(
              labelText: '横のドット数',
              helperText: _gridHint,
              helperMaxLines: 3,
            ),
            onChanged: (_) => _change(() {}),
          ),
        ),
      const SizedBox(height: 12),
      _row(
        '色数の上限',
        '透明も1色として数えます。少ない色数を選ぶほど、近い色がまとまります。',
        _choices(_colors, const {
          0: '自動',
          16: '16',
          24: '24',
          32: '32',
        }, (v) => _colors = v),
      ),
      const Divider(height: 40),
      _section(Icons.layers_outlined, '背景と余白'),
      const SizedBox(height: 8),
      _toggle(
        '背景を自動透過',
        '端から続く単色に近い背景を透明にします',
        _removeBackground,
        (v) => _removeBackground = v,
      ),
      _toggle('透明な余白をトリミング', '上下左右の余白をドット単位で切り取ります', _trim, (v) => _trim = v),
      const Divider(height: 32),
      _section(Icons.auto_fix_high_outlined, '画質調整'),
      const SizedBox(height: 16),
      Column(
        spacing: 12,
        children: [
          _row(
            '色むらの軽減',
            '似た色をまとめて、面のざらつきを抑えます。',
            _strength(_smoothing, (v) => _smoothing = v),
          ),
          _row(
            '輪郭の保護',
            '色の境目や斜めの線をくっきり残します。',
            _strength(_edge, (v) => _edge = v),
          ),
          _row(
            '形の保護',
            'シルエットや細い線、小さな模様を残します。',
            _strength(
              _shape,
              (v) => _shape = v,
              key: const Key('shapeProtection'),
            ),
          ),
        ],
      ),
      const SizedBox(height: 8),
      _toggle(
        'ノイズ除去',
        '点状のノイズを減らします。細い線も消えることがあります',
        _median,
        (v) => _median = v,
      ),
    ],
  );

  Widget _section(IconData icon, String title, {Widget? action}) => Row(
    children: [
      Icon(icon, size: 19, color: _accent),
      const SizedBox(width: 9),
      Expanded(
        child: Text(
          title,
          style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 16),
        ),
      ),
      ?action,
    ],
  );

  Widget _row(String title, String hint, Widget control) => LayoutBuilder(
    builder: (context, constraints) {
      final label = Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(title, style: _label),
          Tooltip(
            message: hint,
            triggerMode: TooltipTriggerMode.tap,
            child: const SizedBox.square(
              dimension: 32,
              child: Icon(Icons.help_outline_rounded, size: 15, color: _muted),
            ),
          ),
        ],
      );
      if (constraints.maxWidth < MediaQuery.textScalerOf(context).scale(278)) {
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [label, control],
        );
      }
      return Row(
        children: [
          Expanded(child: label),
          SizedBox(width: constraints.maxWidth * .56, child: control),
        ],
      );
    },
  );

  Widget _choices<T>(
    T value,
    Map<T, String> choices,
    ValueChanged<T> update, {
    Key? key,
  }) => SegmentedButton<T>(
    key: key,
    showSelectedIcon: false,
    segments: [
      for (final item in choices.entries)
        ButtonSegment(
          value: item.key,
          label: Text(item.value, textAlign: TextAlign.center),
        ),
    ],
    selected: {value},
    onSelectionChanged: _busy
        ? null
        : (selected) => _change(() => update(selected.first)),
  );

  Widget _strength(int value, ValueChanged<int> update, {Key? key}) =>
      _choices(value, const {1: '弱', 2: '中', 3: '強'}, update, key: key);

  Widget _toggle(
    String title,
    String hint,
    bool value,
    ValueChanged<bool> update,
  ) => SwitchListTile(
    contentPadding: EdgeInsets.zero,
    inactiveThumbColor: _muted,
    inactiveTrackColor: const Color(0xff3d4447),
    title: Text(title, style: _label),
    subtitle: Text(hint, style: _caption),
    value: value,
    onChanged: _busy ? null : (v) => _change(() => update(v)),
  );

  String get _outputHint => switch (_outputMode) {
    OutputMode.preserve => _trim ? '元のサイズから透明な余白だけを切り取ります' : '元画像と同じ幅と高さで保存します',
    OutputMode.logical =>
      _trim ? '余白を除いたドット数が保存サイズになります' : '32 × 32 ドットなら、32 × 32 pxで保存します',
  };

  String get _gridHint {
    if (_outputMode == OutputMode.logical) return '縦のドット数は元の縦横比に合わせます';
    if (_source == null) return '画像を選ぶと1ドットの大きさを確認できます';
    final columns = int.tryParse(_gridController.text);
    if (columns != null &&
        columns > 0 &&
        columns <= _width &&
        _width % columns == 0) {
      final pitch = _width ~/ columns;
      if (_height % pitch == 0) {
        return '$columns × ${_height ~/ pitch} ドット  ·  ${_dotSize(pitch)}';
      }
    }
    return '正方形のドットが縦横にぴったり収まる数を指定してください';
  }
}
