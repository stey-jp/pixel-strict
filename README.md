# PixelStrict

AI生成の疑似ピクセルアートを、整数グリッド・1セル1色のPNGへ再構成するローカルアプリです。Flutter UI / Rust core / C ABI FFI。OpenAI API・画像生成・OpenCVは使用しません。

現在のWindows版は **v0.2.4+16**。アプリ名の横の表示とexeの製品バージョンは`app/pubspec.yaml`の同じ値を使います。修正を配布する際はこのversionを更新して再ビルドしてください。Releaseは`flutter build windows --release`で生成する`app/build/windows/x64/runner/Release/`です。初回MVPの`output/PixelStrict-windows-x64.zip`、`output/PixelStrict-android-arm64-debug.apk`は旧版です。[検証結果](VALIDATION.md)と[比較画像](samples/comparison.png)も参照してください。Windows配布時はexe単体ではなくDLL・dataを含むReleaseフォルダー全体が必要です。

## 構成

```text
PixelStrict/
├─ app/          Flutter、手書きFFIバインディング、native asset build hook
├─ core/         UI非依存Rustライブラリ、Cヘッダ、CLI、回帰テスト
├─ samples/      再現可能な合成入力・参照画像・変換結果・比較
├─ scripts/      起動・検証・比較用スクリプト
└─ README.md
```

## Windowsで起動

必要環境: Flutter 3.50.4 / Dart 3.14.4以降、Rust 1.101.0、Visual Studio 2022の「C++によるデスクトップ開発」。Rustバージョンと依存lockfileを固定しています。

```powershell
./scripts/run-windows.ps1
# 起動引数で画像を開く
./scripts/run-windows.ps1 -ImagePath ./samples/house-pseudo.png
```

`./scripts/run-windows.ps1 -LaunchLatest` はチェックアウト中のソース、依存ロック、アセット、Releaseの内容を前回のビルドと照合し、変更や欠落があれば再ビルドしてから起動します。`-BuildOnly` で起動せずに更新できます。デスクトップのショートカットには `powershell.exe -NoProfile -WindowStyle Hidden -File "<プロジェクトの絶対パス>\scripts\run-windows.ps1" -LaunchLatest` を指定します。起動中の旧版と並べて配置した `Release-<version>` も照合対象です。自動でGitの更新を取得する機能はありません。起動時にビルドスクリプトが動くため、信頼できるチェックアウトで使ってください。

Windows用スクリプトは `%USERPROFILE%\development\flutter-3.50.4` があればそのSDKを使い、それ以外はPATHを参照します。Node.jsを使う補助作業は `.node-version` の26系に統一しています。アプリ自体にはNode.jsは不要です。

通常のFlutterコマンドでもビルドできます。native asset hookがRustをreleaseモードでビルドし、共有ライブラリを同梱します。

```powershell
cd app
flutter pub get
flutter run -d windows
flutter build windows --release
```

Developer Modeが無効でプラグインリンクの作成に失敗する場合、`scripts/windows-plugin-links.ps1`が**プロジェクト内だけ**にjunctionを作成します。その後は`--no-pub`を指定してください。OS設定は変更しません。

`core/rust-toolchain.toml`は全対応ターゲットを宣言しています。Rustupによる他OSの標準ライブラリ取得を避けたい場合は、使用OSのRust 1.101.0をインストール後、`RUSTUP_TOOLCHAIN=1.101.0`をプロセス環境変数に設定してください。実際のクロスビルドには対象の`rustup target add --toolchain 1.101.0 <target>`が必要です。

## 操作

1. **画像を選択** からPNG・JPEG・WebPを開きます。WindowsとmacOSでは画面にドロップしても開けます。読み込み後は上部のフォルダーアイコンから別の画像に変更できます。
2. **出力サイズ** で「元のサイズを維持」（初期設定）か「1ドット＝1px」を選びます。例えば192×192pxの画像が32×32ドットなら、前者は192×192px、後者は32×32pxで保存します。
3. 必要に応じて **背景を自動透過** と **透明な余白をトリミング** をオンにします。どちらも初期設定はオフで、個別に使えます。
4. **ドット数** は「自動」で画像から推定します。「手動」では **横のドット数** を入力します。縦のドット数は元の縦横比に合わせて決まります。
5. **色数の上限** は「自動」または16・24・32から選びます。透明も1色として数えます。
6. **色むらの軽減**、**輪郭の保護**、**形の保護** の強さを「弱・中・強」から選びます。初期設定はすべて「中」です。点状のノイズが目立つ場合は **ノイズ除去** をオンにします。細い線まで消える場合はオフに戻してください。
7. **画像を変換** を押し、「変換前」と「変換後」を見比べてから **PNGを保存** を押します。設定を変更した場合はもう一度変換してください。**リセット** を押すと画像を開いたまま初期設定に戻せます。

### 画面の見方

- 横幅960px以上では設定が左、変換・保存ボタンが右上にあります。狭い画面では設定をプレビューの下に並べ、変換・保存ボタンを画面下に固定します。各項目の「？」にポインターを合わせるか、タップすると説明を読めます。
- 比較欄では変換前後の画像が並びます。表示領域が狭いときは「変換前」「変換後」を切り替えます。右上の「−」「＋」で倍率を変更し、「全体を表示」で元に戻せます。倍率は全体表示を1倍とします。
- 拡大・移動は両方の画像に反映されます。再変換時は表示位置を保ち、新しい画像を開くと全体表示に戻ります。プレビューの拡大には最近傍法を使います。
- 保存サイズは「変換後」の横に表示します。プレビューの下にはドット数、1ドットの大きさ、使用色とその一覧、処理時間、候補数が表示されます。

### 透過とトリミング

**背景を自動透過** は、画像外周の過半数を占める近似色を探し、外周から上下左右につながる画素を透明にします。RGB各成分の差が基準色から24以内の画素が対象です。閉じた輪郭の内側の同色は残ります。単色に近い背景向けで、複雑な背景やグラデーション、被写体と背景の色が近い画像では意図どおりに分離できない場合があります。候補がない場合や全面が同色の場合は透過処理をスキップします。

**「1ドット＝1px」でドット数を「自動」にした場合** は、背景を透過する前の画像でグリッドを推定し、選んだグリッドで透過後の色を再判定します。トリミング時に余白でグリッドの原点がずれた整数倍のドット絵は、被写体の縦横の色・透明度の変化がすべて同じドット幅に一致する場合に限り、被写体の位置に合わせて補正します。JPEGの圧縮ノイズやぼかしがある場合は通常の推定を使います。

**透明な余白をトリミング** は変換後に不透明なセルを囲む最小の長方形を保存します。既に透過済みの画像にも使えます。全透明の場合は切り抜きません。以下はトリミング前のサイズです。

- **元のサイズを維持**（Preserve、初期設定）では、1ドットを同じ大きさの正方形で描き、元画像と同じ幅・高さで保存します。1254×1254pxで横418ドットなら、1ドットは3px四方で、出力は1254×1254pxです。
- **1ドット＝1px**（Logical）では、縦横のドット数がそのままPNGの幅と高さになります。同じ1254×1254pxで横418ドットなら、出力は418×418pxです。

「元のサイズを維持」では、1ドットの辺の長さが元画像の幅と高さをどちらも割り切れる必要があります。例えば1254×1254pxでは1ドットが2・3・6・11px四方になる設定は使えますが、4px四方にはできません。「自動」ではこの条件を満たす候補から選びます。希望するドット数を指定できないときは「1ドット＝1px」を選んでください。

入力alphaは128を閾値に0 / 255へ二値化し、透明画素はRGBA=(0,0,0,0)に統一します。アンチエイリアス・半透明境界・ディザリングなし。入力上限は64 MiB、各辺8192px、合計16,777,216画素。論理セル数上限はPreserveで1,048,576、Logicalでは従来どおり262,144です。

変換中はUIを止めず、操作をロックして結果の取り違えを防ぎます。設定変更時は古い結果の保存を無効化します。PNGには時刻・乱数などを埋め込まず、同じ実行環境・入力・設定で同一バイト列になります。

## 処理設計

1. ヘッダ段階で寸法と形式を検査し、制限付きでdecode。
2. アルファを二値化。任意の3×3 Medianは不透明画素だけを対象とし、2行分の作業領域で元の値を保ちながら処理。背景の自動透過を指定した場合は減色前に処理します。
3. RGB各5bitの重み付きヒストグラムをOKLabへ変換。farthest-point初期化では各色の最短距離を再利用。weighted k-meansは最大8回で、中心が変わらなければ終了します。ditheringなし。
4. 元画像からセル候補を生成。Preserveは`gcd(width, height)`の全約数を整数pixel pitch候補とし、均等な正方形セルとモード別セル数上限を満たす候補のみ使用します。Logicalは従来どおり非整除寸法も整数区間へ分割。どちらも全入力画素を1回ずつ所属させます。
5. 微小な色ノイズを抑えた横・縦のOKLab色差投影から境界整合度を求め、上位8候補＋可能なら原寸候補を精査。境界付近の±1pxを評価し、非整数拡大による位置の丸めを許容します。
6. 占有率・空間共分散・周囲8セルからFLAT / EDGE / DETAIL / UNKNOWN / **LINE**に分類。透明境界と外周につながる面の高コントラスト境界をsilhouette候補にします。1〜2セル幅の線・斜線・端点・曲がり角をLINEとして保護。近似色をまとめた8連結成分で2〜6セルの小形状を保護し、セル内の高コントラストな少数派色も連結性を確認します。
7. `占有率 + 周囲／エッジの連続性 + LINE／silhouette／小形状ボーナス − 孤立ペナルティ − 不要な色差`で決定。ユーザーのsmoothingにFLAT=1、EDGE=0.10、LINE=0.025、DETAIL=0.035、UNKNOWN=0.10、silhouette=0.015の領域係数を掛けます。単独の近似色ノイズは面へ統合します。
8. FLATを起点に固定seedとの色差を制限して面を再統合。LINEと小形状を多数決で消しません。silhouetteを統合の起点にせず、同じ面へ吸収できる色差も通常の20%までに制限します。透明／不透明や高コントラストな外形は統合できません。
9. 従来の面均一性・入力誤差・境界整合度に、外形保持・出力上の線の接続・小形状保持・角／境界整合性を追加。全候補で共通の元画像プローブ（最大16,384件）を参照するため、粗い候補でLINEや小形状の検出数がゼロになっても無条件に高得点にはなりません。形状の保持率が低い場合は境界整合度の加点も下げます。細分化コストは横セル数が2倍になるごとに加算し、拡大された入力で不要なセル分割を優遇しません。
10. トリミング指定時は出力対象セルを絞り、新規RGBAバッファへ決定済みセル色を直接描画しPNG encode。Preserveは元画像サイズへ1セル`P×P`画素、Logicalはグリッドサイズへ1セル1画素。アンチエイリアス、補間、半透明境界、サブピクセル座標は発生しません。

セル判定は変更前のセル統計を参照します。面の再統合では、領域全体を集計してから色を更新し、確定した領域は以降の集計から除外します。パレット間色差と候補ごとの境界整合度は一度だけ計算します。単色セルは統計配列を持たず、混色セルは出現色だけの統計を保持します。選択肢が1色なら採点を省きます。明度による境界・斜線の補正は`core/src/cell/tone.rs`に分離しています。

縦横の細い直線がセル境界をまたぐ場合は、線方向の最大5セルで占有量を比較し、両側を線として選ぶことで生じる幅の揺れを抑えます。元画像で境界に接していること、3セル以上の直線の支持、十分に細いことを確認し、離れた平行線・太い線・曲がり角・交差部はこの補正から除きます。線の色が変わる場所では、背景との色差に対して十分近い色の細線を連続性の補助に使います。隣セルに元の色が存在する場合や、近い色が広い面を占める場合にはこの補助を適用しません。色を新設せず、元のセルにある色から選択します。

Autoでは線の中央色・連続性に加え、線幅も元画像と比較します。出力の同色領域を線の両側へ各64セルまで調べ、元画像上の幅へ換算するため、PreserveとLogicalで同じ評価になります。過度に太く／細くなった候補はShapeと境界整合度の加点を下げます。幅のある線には元の幅の25%（整数切り捨て）の境界誤差を許容し、1pxの線には余分な1pxを許容しません。探索上限で両端が不明な場合は確認できた幅による控えめな評価に留めます。

建物向けの保護ボーナス・領域係数・候補評価重みは`core/src/cell.rs`の`ShapeBalance` / `BUILDING`に分離しています。building / character / iconを選ぶプリセットUIは未実装です。新規依存は追加していません。

柱のような広い面同士の直線境界は、細線とは別に元画像の位置を調べます。隣接セルがそれぞれ同じ面を75%以上占め、最大5セル・各3走査線の80%以上で境界位置が一致する場合だけ、セル内で広い側の面の色へ選択を制限します。隣接する細線を面と誤認しない条件を設け、元セルにない色は追加しません。縦横に同じ処理を行い、領域統合による再移動も防ぎます。量子化前から位置が揺れる境界や斜線を一律に直線へ置き換える処理ではありません。

減色後の色だけで境界を確認できない場合は、減色前の明度を補助にします。両面の明度差が24/255を超え、局所的な変化が両面の差の25%以上ある不透明な境界に限定。入力のぼけで境界が1pxずれても、同じ側のセルへ丸められる位置だけを支持として扱います。すでにセル全体が同じ面なら、この補助で色を固定せず通常の面統合を続けます。入力1画素につき1 byte（最大16 MiB）の明度を保持し、補間・色の追加・描画方法の変更は行いません。

直線の内側で3色以上の近い明暗が競合する場合は、元の明るさとの誤差も色選択に加えます。縦横の同方向に5セル連続し、元画像の平均明度差が6/255以内、そのうち3セル以上で色が競合する場合だけ適用。通常は前後2セルずつを参照し、端点や明暗の切り替わりでは、同じ陰影が続く側を最大4セルまで調べます。切れ目や明度・方向の変化で探索を止め、離れた領域を飛び越えて支持を集めません。細い陰影へのLINE加点を弱め、元セルにある色から選びます。保護された小形状、透明画素を含むセルは補正対象外です。セル全体の明度平均は1セル4 bytes（最大4 MiB）。判定は元のセル情報を参照し、描画済みの隣セルから色を伝播させません。

位置を固定した境界セルでは、採用する側の面だけの元明度を参照します。候補色の制限を保ったまま、同じ面の2色以上から選択。候補同士のOKLab二乗距離が0.004以内、明度幅が10/255以上、最も近い色と次の色の明度誤差に4/255以上の差がある場合に限ります。中間色に近い曖昧な場合や小さな色差では従来の判定を維持し、面のノイズによる色の切り替わりを抑えます。面の明度の保持に1セル4 bytes（最大4 MiB）を追加します。境界の位置判定・パレット・整数矩形描画は変更しません。

斜めの帯や陰影には、元画像の明度を整数座標で照合する補助を追加しています。浅い斜線・急な斜線・両傾斜を調べ、途中を飛ばさず4区間以上の連続性を確認。階段の位相差は±1pxまで許容します。通常の帯は元セルの平均明度を参照し、両側が同じ背景の細線は線色を保持。明度幅20/255未満の微小な面ノイズや、中間色付近の曖昧な面には適用しません。境界の位置制限・小形状・透明部分の保護を優先し、パレットと整数単色矩形描画は維持します。追加バッファ・依存なし。方向照合による速度への影響はVALIDATION.mdに記載しています。

既存Pixel Art Fixer / Pixel Snapperのコードはコピーしていません。正規グリッドへの再構成とSurface Strict / Edge Strict / Shape Strictを独自実装しています。Autoと外形判定は軽量な近似で、物体の意味理解や元グリッドの厳密復元ではありません。量子化や任意のMedianで既に消えた色・細部は後段では復元できません。1セル内に複数の形がある場合は1セル1色の制約が優先されます。非整数拡大、オフセット、密な植物、意図的な色テクスチャはドット数を「手動」、形の保護を「強」、ノイズ除去をオフにした結果も比較してください。JPEGのEXIF回転・ICC色管理・アニメーションの再生はMVP対象外です。

## Rust CLI

Flutterなしで実行できます。入力／出力パスは日本語・空白に対応。既存ファイルは上書きしません。

```powershell
cargo run --release --manifest-path core/Cargo.toml --bin pixelstrict -- samples/house-pseudo.png output.png --grid auto --output preserve --colors 24 --smoothing 3 --edge 2 --shape 2 --report report.json
# 手動Grid（1254×1254入力なら3pxセル）
cargo run --release --manifest-path core/Cargo.toml --bin pixelstrict -- input.png strict.png --grid 418 --output preserve --colors 16 --median
# 背景を透過し、透明な余白を除去
cargo run --release --manifest-path core/Cargo.toml --bin pixelstrict -- input.png sprite.png --remove-background --trim
# 従来の論理ピクセル原寸出力
cargo run --release --manifest-path core/Cargo.toml --bin pixelstrict -- input.png logical.png --grid 64 --output logical
```

`--output preserve|logical`は省略時`preserve`です。FFIのOptions JSONも`"output_mode":"preserve"` / `"logical"`を受け付け、旧JSONのように未指定ならPreserveになります。C ABIの関数・所有権は変更していません。

`--shape 1|2|3` / JSONの`shape_protection`は省略時2（中）です。既存JSONはそのまま受け付けます。Shape弱も保護を有効にした弱いボーナスで、旧アルゴリズムへ戻すモードではありません。

JSONでは `remove_background` と `trim` を個別に指定します。どちらも既定値は `false` です。Reportの `background_pixels_removed` は透過した入力画素数、`grid` は切り抜き前の評価グリッド、`crop` はグリッド内の切り抜き範囲（左上基準の `x, y, width, height`、単位はセル）です。実際のPNGサイズは `output_width` と `output_height` で確認できます。

余白のずれを補正した場合は、`source_region` が元画像内のグリッド対象範囲を入力ピクセル単位で示します。候補スコアと分類の集計はグリッド推定時点の値です。出力画面にはセル数が変わったときに「32 × 32 → 32 × 27」のように表示します。Logical出力では常に1セル＝1pxです。

Reportの`classes`は **[FLAT, EDGE, DETAIL, UNKNOWN, LINE]** の5要素です。先頭4要素の位置を維持して末尾にLINEを追加しました。トップレベルに`silhouette_count`（外形候補セル数）、`preserved_detail_count`（保護色を残した小形状セル数。物体数ではない）、`line_continuity_score`、`shape_score`を追加。各候補の`metrics`にはさらに`silhouette_retention`、`line_continuity_retention`、`line_width_retention`、`small_detail_retention`、`corner_edge_consistency`を出します。保持指標は0〜1で、対象がない項目は1です。`shape_score`では線の連続性に線幅保持率を掛けて評価します。画質の保証値ではありません。PNGは決定論的ですが、Reportの`processing_ms`は実測時間なので変動します。

Reportは既存の`source_width` / `source_height` / `grid`等を保持し、`output_mode`、`output_width`、`output_height`、`cell_pitch`を追加します。`cell_pitch`は**出力上の正方形セルの一辺（px）**で、Logicalは常に1です。例: 1254×1254・Grid 418×418なら、Preserveは`output_width=1254, output_height=1254, cell_pitch=3`、Logicalは`output_width=418, output_height=418, cell_pitch=1`です。

`core/include/pixelstrict.h`が外部向けC ABIです。呼出元が`ps_alloc`した入力は`ps_dealloc`、返された結果は`ps_result_free`で1回解放します。JSONとPNGのポインタは結果ハンドルの解放まで有効です。処理エラーはJSONの`error`として返し、panicはFFI境界で捕捉します。Flutter側は結果をコピーしてからnativeメモリを解放し、`Isolate.run`で呼び出します。

## 静的ライブラリ

通常のFlutterビルドでは共有ライブラリを使います。Windows x64用の静的ライブラリは、プロジェクト直下で `./scripts/build-static.ps1` を実行すると `core/target/static/pixelstrict_core.lib` に生成されます。Visual StudioのC++ツールが必要です。Android NDK付属の `llvm-objcopy.exe` を自動検出し、利用可能ならデバッグ情報も削除します。`-ObjCopy` で実行ファイルのパスも指定できます。リンク検査に失敗した場合は出力を更新しません。

他の環境では `core` ディレクトリで `cargo rustc --locked --lib --profile compact --crate-type staticlib` を実行してください。単独ビルドでLTOを有効にし、C ABIから使わないRustのコードを削減します。

## テスト・比較

サンプルの生成先は、実行ディレクトリにかかわらずリポジトリ内の `samples/` と `samples/shape/` です。既存のサンプルを上書きしたくない場合は、各コマンドの末尾に `-- 出力先` を指定してください。

```powershell
cargo test --locked --manifest-path core/Cargo.toml
cargo clippy --locked --manifest-path core/Cargo.toml --all-targets -- -D warnings
cargo run --release --locked --manifest-path core/Cargo.toml --example samples
cargo run --release --locked --manifest-path core/Cargo.toml --example shape_samples
python scripts/compare_samples.py  # Pillow 13以降。アプリ実行には不要
cd app
flutter analyze --no-pub
flutter test --no-pub
flutter test integration_test/conversion_test.dart -d windows --no-pub --dart-define=SAMPLE_PATH=C:/absolute/path/samples/house-pseudo.png
```

合成サンプルは実際のAI生成画像ではなく、正解グリッドが既知の画像に色ノイズ・境界混色を加えた制御実験です。`samples/comparison.png`は参照／入力／Auto／平滑化弱／強の比較、`samples/comparison.json`は色数・RGB誤差・処理時間です。時間はマシンと実行条件で変動します。実際のAI画像に対する広範な品質保証、異なるCPU間の浮動小数点演算を含むバイト一致は未検証です。

形の保護の再現用fixtureは[`samples/shape`](samples/shape/README.md)にあります。旧版との比較では、同じ解像度・強いsmoothingで消えていた低コントラストの窓枠・縁と小形状を保持し、単独ノイズの除去を維持しています。

ネイティブアプリのためWeb用PSI／Lighthouse／Chrome DevTools Issues監査の対象URLはありません。代わりにRust回帰テスト、Dart静的解析、画面サイズ別widgetテスト、Windows FFI統合テストと実画面確認を実施します。

## 他OS

| OS | ビルド | 前提 |
| --- | --- | --- |
| Windows x64 / ARM64 | `flutter build windows --release` | Windows、Visual Studio C++、対応Rust target |
| macOS Intel / Apple Silicon | `flutter build macos --release` | macOS、Xcode、CocoaPods、対応Rust targets |
| iOS device / simulator | `flutter build ios --release --no-codesign` / `flutter build ios --simulator` | macOS、Xcode、iOS 15+、署名は配布時に設定 |
| Android ARM / ARM64 / x64 | `flutter build apk --release` | Android SDK、NDK 27+、JDK、対応Rust targets |

画像選択・保存はfile_picker、D&Dはdesktop_dropを使用。macOS sandboxのuser-selected read/write entitlementを設定済みです。各OSのrunnerとnative asset hookを用意しており、FFI/core/UIは共通です。AndroidのReleaseは署名設定がなければ未署名です。配布時はGit対象外の `app/android/key.properties` に `storeFile`（絶対パスまたは `app/android` 基準）、`storePassword`、`keyAlias`、`keyPassword` を設定してください。鍵とパスワードは公開しないでください。

Windows x64のReleaseビルド・UI操作・FFI統合テスト、Android ARM64のdebug / release APKビルドを確認済みです。統合テスト後にAndroidのRelease版を作る際は、`flutter build apk --release --target-platform android-arm64` でプラグイン登録を再生成してください。`--no-pub` を付けると開発用の `integration_test` が登録に残り、コンパイルが失敗する場合があります。macOS / iOS向けRustコアは`cargo check`に成功していますが、Apple向けアプリのリンク・署名・実機検証にはmacOS / Xcodeが必要です。Android端末でのファイル選択・保存・FFI動作は未検証です。Windows「送る」、macOS共有、iOS Share Extension / Shortcut、Android Share Intentは将来対応として未実装です。

Windowsの再ビルド中はAndroidのReleaseビルドを並行実行しないでください。Flutterが共通のプラグイン登録ファイルを更新します。

`file_picker 13.6.3` が `cross_file 0.3` を必要とするため、`desktop_drop` は共存可能な最新の0.8.4を使用しています。Androidではこのプラグインの旧Kotlin Gradle Plugin利用に関する警告が出ます。Rustのビルドには `native_toolchain_rust` がFlutterから渡される対象APIを使用します。

## アイコン

アプリアイコンは`app/assets/branding/pixelstrict.svg`の整数グリッドのPを使用します。Windowsの実行ファイル／ウィンドウ、macOS / iOSのAppIcon、Androidの通常／adaptive／monochromeアイコン、Flutter内ロゴへ設定済みです。画像の再出力は`python scripts/generate_icons.py`（開発時のみPillowが必要）。通常のビルド・アプリ実行にはPythonは不要です。

## 使用する主な依存

- Rust: image（PNG / JPEG / WebPのみ）、serde、serde_json。
- Flutter実行時: material_ui、file_picker、desktop_drop。FFIはDart標準`dart:ffi`。
- ビルド時: hooks、code_assets、native_toolchain_rust。各依存のライセンスはパッケージに従います。
- [Flutter Native FFI / build hooks](https://docs.flutter.dev/platform-integration/bind-native-code)
- [native_toolchain_rust](https://pub.dev/packages/native_toolchain_rust)
- [file_picker](https://pub.dev/packages/file_picker)
