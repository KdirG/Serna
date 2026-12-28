#!/usr/bin/env bash
set -euo pipefail

FFMPEG_VERSION="${FFMPEG_VERSION:-7.1.1}"
LAME_VERSION="${LAME_VERSION:-3.100}"
ZLIB_VERSION="${ZLIB_VERSION:-1.3.1}"
PREFIX="/tmp/serna-win64-prefix"
SRC_DIR="/tmp/serna-ffmpeg-src"
HOST="x86_64-w64-mingw32"
OUT_EXE="${1:-/mnt/c/Users/kadir/.gemini/antigravity/scratch/serna-browser/src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe}"

echo "[Serna] Installing MinGW-w64 cross-compilation toolchain in WSL..."
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends \
  mingw-w64 \
  nasm \
  pkg-config \
  make \
  autoconf \
  automake \
  libtool \
  curl \
  xz-utils \
  ca-certificates

mkdir -p "$SRC_DIR" "$PREFIX/include" "$PREFIX/lib/pkgconfig"

if [ ! -f "$PREFIX/lib/libz.a" ]; then
  echo "[Serna] Building static zlib ${ZLIB_VERSION}..."
  cd "$SRC_DIR"
  curl -fsSL "https://github.com/madler/zlib/releases/download/v${ZLIB_VERSION}/zlib-${ZLIB_VERSION}.tar.xz" -o zlib.tar.xz
  rm -rf "zlib-${ZLIB_VERSION}"
  tar -xf zlib.tar.xz
  cd "zlib-${ZLIB_VERSION}"
  make -f win32/Makefile.gcc PREFIX="${HOST}-" libz.a -j"$(nproc)"
  cp libz.a "$PREFIX/lib/"
  cp zlib.h zconf.h "$PREFIX/include/"
  cat > "$PREFIX/lib/pkgconfig/zlib.pc" <<EOF
prefix=${PREFIX}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include
Name: zlib
Description: zlib compression library
Version: ${ZLIB_VERSION}
Libs: -L\${libdir} -lz
Cflags: -I\${includedir}
EOF
fi

if [ ! -f "$PREFIX/lib/libmp3lame.a" ]; then
  echo "[Serna] Building static libmp3lame ${LAME_VERSION}..."
  cd "$SRC_DIR"
  curl -fsSL "https://downloads.sourceforge.net/project/lame/lame/${LAME_VERSION}/lame-${LAME_VERSION}.tar.gz" -o lame.tar.gz
  rm -rf "lame-${LAME_VERSION}"
  tar -xf lame.tar.gz
  cd "lame-${LAME_VERSION}"
  ./configure \
    --host="${HOST}" \
    --prefix="${PREFIX}" \
    --enable-static \
    --disable-shared \
    --disable-frontend \
    --disable-decoder \
    --disable-gtktest \
    CFLAGS="-O2"
  make -j"$(nproc)"
  make install
fi

echo "[Serna] Downloading & configuring minimal FFmpeg ${FFMPEG_VERSION}..."
cd "$SRC_DIR"
if [ ! -f "ffmpeg-${FFMPEG_VERSION}.tar.xz" ]; then
  curl -fsSL "https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VERSION}.tar.xz" -o "ffmpeg-${FFMPEG_VERSION}.tar.xz"
fi
rm -rf "ffmpeg-${FFMPEG_VERSION}"
tar -xf "ffmpeg-${FFMPEG_VERSION}.tar.xz"
cd "ffmpeg-${FFMPEG_VERSION}"

export PKG_CONFIG_PATH="${PREFIX}/lib/pkgconfig"

./configure \
  --arch=x86_64 \
  --target-os=mingw32 \
  --cross-prefix="${HOST}-" \
  --pkg-config=pkg-config \
  --pkg-config-flags="--static" \
  --prefix="${PREFIX}" \
  --extra-cflags="-I${PREFIX}/include -O2" \
  --extra-ldflags="-L${PREFIX}/lib -static -static-libgcc -static-libstdc++" \
  --enable-static \
  --disable-shared \
  --enable-small \
  --disable-everything \
  --disable-doc \
  --disable-debug \
  --disable-ffplay \
  --disable-ffprobe \
  --disable-autodetect \
  --enable-ffmpeg \
  --enable-zlib \
  --enable-schannel \
  --enable-libmp3lame \
  --enable-network \
  --enable-protocol=file,pipe,http,https,tcp,tls,crypto,hls,concat,data,subfile \
  --enable-demuxer=mov,matroska,hls,mpegts,mpegps,mp3,aac,ogg,flac,wav,flv,live_flv,avi,ac3,eac3,webvtt,srt,ass,concat,image2,mjpeg \
  --enable-muxer=mp4,mov,matroska,webm,mp3,ipod,adts,mpegts,ogg,opus,flac,wav,webvtt,srt,null \
  --enable-decoder=aac,aac_latm,mp3,mp3float,opus,vorbis,flac,ac3,eac3,alac,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s32le,pcm_f32le,pcm_u8,webvtt,subrip,srt,ass,movtext \
  --enable-encoder=libmp3lame,aac,pcm_s16le,movtext,webvtt,srt,subrip \
  --enable-parser=h264,hevc,vp8,vp9,av1,mpeg4video,aac,aac_latm,mpegaudio,opus,vorbis,flac,ac3 \
  --enable-bsf=aac_adtstoasc,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata,vp9_superframe,vp9_raw_reorder,av1_metadata,av1_frame_merge,av1_frame_split,chomp,remove_extra,null \
  --enable-filter=aresample,aformat,anull,abuffer,abuffersink,volume,channelsplit,channelmap,pan

echo "[Serna] Compiling minimal FFmpeg..."
make -j"$(nproc)"
"${HOST}-strip" --strip-all ffmpeg.exe

mkdir -p "$(dirname "$OUT_EXE")"
cp ffmpeg.exe "$OUT_EXE"
ls -lh "$OUT_EXE"
echo "[Serna] Done!"
