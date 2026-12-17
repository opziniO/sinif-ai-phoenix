#!/bin/bash
set -euo pipefail

VER="3.12.0"
PKG_NAME="sinif-ai-phoenix"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

for F in Cargo.toml build.rs native/vision_bridge.h native/vision_bridge.cpp src/bin/sinif_ai_phoenix.rs src/bin/kelime_oyunu.rs; do
  if [ ! -s "$F" ]; then
    echo "HATA: $F eksik veya bos (0 byte)!"
    exit 1
  fi
  sed -i 's/\r$//' "$F"
  if head -n 1 "$F" | grep -q '^cat <<'; then
    echo "HATA: $F ilk satirinda 'cat <<' kalmis, temizle!"
    exit 1
  fi
done

sed -i 's/let p = ui\.painter();/let p = ui.painter().clone();/g' src/bin/*.rs
sed -i 's/self\.zil\.gunluk_program\.get(&gun) {/self.zil.gunluk_program.get(\&gun).cloned() {/g' src/bin/sinif_ai_phoenix.rs

# 2. nesil Intel i3 (Sandy Bridge) uyumu: AVX2 / AES-NI kapali
for F in src/bin/sinif_ai_phoenix.rs src/bin/kelime_oyunu.rs; do
  if grep -q '\.convex_polygon(' "$F" && ! grep -q '__PhoenixPainterExt' "$F"; then
    cat << 'EOF_PATCH' >> "$F"

#[allow(dead_code)]
trait __PhoenixPainterExt {
    fn convex_polygon(
        &self,
        points: Vec<eframe::egui::Pos2>,
        fill: eframe::egui::Color32,
        stroke: eframe::egui::Stroke,
    );
}

impl __PhoenixPainterExt for eframe::egui::Painter {
    fn convex_polygon(
        &self,
        points: Vec<eframe::egui::Pos2>,
        fill: eframe::egui::Color32,
        stroke: eframe::egui::Stroke,
    ) {
        self.add(eframe::egui::Shape::convex_polygon(points, fill, stroke));
    }
}
EOF_PATCH
  fi
done
export RUSTFLAGS="-C target-cpu=x86-64"
cargo build --release

WORK_DIR="/tmp/deb_build/${PKG_NAME}_${VER}_amd64"
rm -rf /tmp/deb_build
mkdir -p "$WORK_DIR/DEBIAN" "$WORK_DIR/opt/phoenix" "$WORK_DIR/usr/share/applications"

cp -f target/release/sinif_ai_phoenix target/release/kelime_oyunu "$WORK_DIR/opt/phoenix/"
chmod 755 "$WORK_DIR/opt/phoenix/sinif_ai_phoenix" "$WORK_DIR/opt/phoenix/kelime_oyunu"

[ -d assets ] && cp -rf assets "$WORK_DIR/opt/phoenix/"
cp -f ./*.onnx "$WORK_DIR/opt/phoenix/" 2>/dev/null || true
cp -f mufredat_sorulari.json zil_programi.json "$WORK_DIR/opt/phoenix/" 2>/dev/null || true

ICON_LINE="Icon=camera-web"
[ -f "$WORK_DIR/opt/phoenix/assets/wakey.png" ] && ICON_LINE="Icon=/opt/phoenix/assets/wakey.png"

cat << EOF_DESK > "$WORK_DIR/usr/share/applications/sinif-ai-phoenix.desktop"
[Desktop Entry]
Type=Application
Name=Sınıf AI V3.12 Phoenix
Comment=Akıllı tahta katılım analizi ve enerji tasarruf sistemi
Exec=/opt/phoenix/sinif_ai_phoenix
Path=/opt/phoenix
$ICON_LINE
Terminal=false
Categories=Education;
EOF_DESK

cat << EOF_DESK > "$WORK_DIR/usr/share/applications/kelime-oyunu.desktop"
[Desktop Entry]
Type=Application
Name=Sınıf AI - Kelime Oyunu
Comment=MEB ve YDT İngilizce kelime yarışması
Exec=/opt/phoenix/kelime_oyunu
Path=/opt/phoenix
Icon=applications-games
Terminal=false
Categories=Education;Game;
EOF_DESK

RAW_DEPS=""
for BIN in target/release/sinif_ai_phoenix target/release/kelime_oyunu; do
  while IFS= read -r LIBPATH; do
    [ -z "$LIBPATH" ] && continue
    [ ! -e "$LIBPATH" ] && continue
    REAL_LIB=$(readlink -f "$LIBPATH" 2>/dev/null || echo "$LIBPATH")
    PKG=$(dpkg -S "$LIBPATH" 2>/dev/null || dpkg -S "/usr$LIBPATH" 2>/dev/null || dpkg -S "$REAL_LIB" 2>/dev/null || true)
    PKG=$(echo "$PKG" | head -n 1 | cut -d: -f1)
    [ -n "$PKG" ] && RAW_DEPS="$RAW_DEPS $PKG"
  done < <(ldd "$BIN" 2>/dev/null | awk '/=> \// {print $3}')
done
DEPS=$(echo "$RAW_DEPS" | tr ' ' '\n' | grep -v '^$' | sort -u | paste -sd ',' - | sed 's/,/, /g' || true)
[ -z "$DEPS" ] && DEPS="libc6"

SIZE_KB=$(du -sk "$WORK_DIR/opt" "$WORK_DIR/usr" | awk '{s+=$1} END {print s}')

cat << EOF_CTRL > "$WORK_DIR/DEBIAN/control"
Package: $PKG_NAME
Version: $VER
Section: education
Priority: optional
Architecture: amd64
Installed-Size: $SIZE_KB
Maintainer: Sınıf AI Ekibi <sinif-ai@local>
Depends: $DEPS
Description: Sınıf AI V3.12 Phoenix Akıllı Tahta Sistemi
 Pardus ETAP akıllı tahtalar için yüz tespiti tabanlı ders katılım takibi,
 boş sınıf kapanma uyarısı ve İngilizce kelime oyunu paketi.
EOF_CTRL

cat << 'EOF_POST' > "$WORK_DIR/DEBIAN/postinst"
#!/bin/bash
set -e

mkdir -p /opt/phoenix/ders_raporlari
chmod 755 /opt/phoenix/sinif_ai_phoenix /opt/phoenix/kelime_oyunu
chmod 777 /opt/phoenix/ders_raporlari
chmod 1777 /opt/phoenix

for F in gecmis_kayitlar.json sinif_egitim_acilar.json; do
  [ ! -f "/opt/phoenix/$F" ] && echo "[]" > "/opt/phoenix/$F"
  chmod 666 "/opt/phoenix/$F"
done

[ ! -f "/opt/phoenix/sinif_skor.json" ] && echo '{"puan":0,"dogru":0,"yanlis":0}' > "/opt/phoenix/sinif_skor.json"
chmod 666 "/opt/phoenix/sinif_skor.json"
[ -f "/opt/phoenix/zil_programi.json" ] && chmod 666 "/opt/phoenix/zil_programi.json"

for HOME_DIR in /home/*; do
  [ -d "$HOME_DIR" ] || continue
  USR=$(stat -c '%U' "$HOME_DIR")
  USR_GRP=$(stat -c '%U:%G' "$HOME_DIR")
  id "$USR" >/dev/null 2>&1 || continue

  DESK=""
  if [ -d "$HOME_DIR/Masaüstü" ]; then
    DESK="$HOME_DIR/Masaüstü"
  elif [ -d "$HOME_DIR/Desktop" ]; then
    DESK="$HOME_DIR/Desktop"
  fi
  [ -z "$DESK" ] && continue

  for DSK in sinif-ai-phoenix.desktop kelime-oyunu.desktop; do
    cp -f "/usr/share/applications/$DSK" "$DESK/$DSK"
    chown "$USR_GRP" "$DESK/$DSK"
    chmod 755 "$DESK/$DSK"
    if command -v gio >/dev/null 2>&1; then
      su -s /bin/sh "$USR" -c "gio set '$DESK/$DSK' metadata::trusted true" 2>/dev/null || true
    fi
  done
done
EOF_POST
chmod 755 "$WORK_DIR/DEBIAN/postinst"

cat << 'EOF_RM' > "$WORK_DIR/DEBIAN/postrm"
#!/bin/bash
set -e
if [ "$1" = "remove" ] || [ "$1" = "purge" ]; then
  for HOME_DIR in /home/*; do
    rm -f "$HOME_DIR/Masaüstü/sinif-ai-phoenix.desktop" "$HOME_DIR/Masaüstü/kelime-oyunu.desktop"
    rm -f "$HOME_DIR/Desktop/sinif-ai-phoenix.desktop" "$HOME_DIR/Desktop/kelime-oyunu.desktop"
  done
fi
EOF_RM
chmod 755 "$WORK_DIR/DEBIAN/postrm"

OUT_DEB="$SCRIPT_DIR/${PKG_NAME}_${VER}_amd64.deb"
dpkg-deb --build --root-owner-group "$WORK_DIR" "$OUT_DEB"
echo "HAZIR: $OUT_DEB"
ls -lh "$OUT_DEB"
