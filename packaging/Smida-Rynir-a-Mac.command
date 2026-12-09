#!/bin/bash
# Smíðar ReelNotes á Mac. Tvísmelltu á þessa skrá í Finder (eða dragðu hana inn í Terminal
# og ýttu á Enter). Hún sækir það sem vantar, smíðar ReelNotes.app og býr til ReelNotes.dmg
# sem má afrita á allar Mac-tölvur vinnustaðarins.
set -e
cd "$(dirname "$0")"
# Pakkinn getur legið í möppu ofan við kóðann (Rynir-Mac-smidi/) eða í packaging/.
if [ -f "kodi/Cargo.toml" ]; then cd kodi; elif [ -f "../Cargo.toml" ]; then cd ..; fi

say_step() { printf '\n\033[1;34m==> %s\033[0m\n' "$1"; }
fail() {
  printf '\n\033[1;31m%s\033[0m\n' "$1"
  echo "Ýttu á Enter til að loka."; read -r _; exit 1
}

say_step "1/5  Athuga Apple-þróunartól (Command Line Tools)"
if ! xcode-select -p >/dev/null 2>&1; then
  xcode-select --install || true
  fail "Gluggi opnaðist til að setja upp Command Line Tools. Smelltu á „Install“, bíddu þar til það klárast og tvísmelltu svo aftur á þessa skrá."
fi

say_step "2/5  Athuga Rust"
if [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
elif ! command -v cargo >/dev/null 2>&1; then
  echo "Rust vantar; sæki það frá rustup.rs (tekur nokkrar mínútur)…"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal \
    || fail "Gat ekki sett upp Rust. Athugaðu nettenginguna og reyndu aftur."
  export PATH="$HOME/.cargo/bin:$PATH"
fi

say_step "3/5  Athuga ffmpeg (þarf til að spila myndbönd)"
if [ -x packaging/mac-ffmpeg/ffmpeg ] && [ -x packaging/mac-ffmpeg/ffprobe ]; then
  echo "ffmpeg fylgir pakkanum og fer inn í forritið."
else
  BREW=""
  for b in /opt/homebrew/bin/brew /usr/local/bin/brew; do [ -x "$b" ] && BREW="$b"; done
  if [ -n "$BREW" ]; then
    if ! "$BREW" list ffmpeg >/dev/null 2>&1; then
      echo "Set upp ffmpeg með Homebrew…"
      "$BREW" install ffmpeg || echo "Gat ekki sett upp ffmpeg núna; ReelNotes smíðast samt."
    else
      echo "ffmpeg er þegar uppsett (Homebrew)."
    fi
  else
    echo "ATH: Homebrew og ffmpeg fundust ekki. ReelNotes smíðast samt, en til að spila myndbönd"
    echo "þarf hver Mac ffmpeg (sjá MAC-LEIDBEININGAR.md)."
  fi
fi

say_step "4/5  Smíða ReelNotes (fyrsta skiptið tekur 5-15 mínútur)"
say_step "5/5  …og bý til ReelNotes.dmg til dreifingar"
sh packaging/build-mac.sh || fail "Smíðin mistókst. Sendu skjáskot af þessum glugga."

printf '\n\033[1;32mTilbúið!\033[0m  %s/dist/ReelNotes.dmg\n' "$(pwd)"
echo "Opnaðu ReelNotes.dmg og dragðu ReelNotes yfir í Applications."
open dist
echo "Ýttu á Enter til að loka."; read -r _
