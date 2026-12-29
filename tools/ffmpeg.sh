#!/bin/bash
# tools/ffmpeg.sh arm64|x86_64: a small ffmpeg for the film editor, hardware encoders through Android's NDK
set -e
# ffmpeg-7.1.2 from ffmpeg.org lies unpacked there.
HERE=$(cd "$(dirname "$0")" && pwd)
cd "${LEAFY_KIT:-$(dirname "$0")/../../narzedzia}/ffmpeg"
T=$(echo ../sdk/ndk/*)/toolchains/llvm/prebuilt/linux-x86_64/bin; T=$(realpath $T)
grep -q leafy_binder ffmpeg-7.1.2/fftools/ffmpeg.c || cat "$HERE/ffmpeg-android.c" >>ffmpeg-7.1.2/fftools/ffmpeg.c
grep -q "FFAMediaFormat \*format);" ffmpeg-7.1.2/libavcodec/mediacodecenc.c || patch -p1 -d ffmpeg-7.1.2 <"$HERE/ffmpeg.patch"
case $1 in arm64) A=aarch64; C=aarch64-linux-android31; X="";; x86_64) A=x86_64; C=x86_64-linux-android31; X="--disable-x86asm --disable-inline-asm";; esac
mkdir -p out-$1; cd out-$1
../ffmpeg-7.1.2/configure --target-os=android --arch=$A --enable-cross-compile --cc=$T/$C-clang --cxx=$T/$C-clang++ --ar=$T/llvm-ar --nm=$T/llvm-nm --ranlib=$T/llvm-ranlib --strip=$T/llvm-strip $X \
 --enable-gpl --enable-version3 --disable-everything --disable-doc --disable-ffplay --disable-debug --disable-network --disable-avdevice --disable-postproc --enable-small --enable-pic --disable-iconv --disable-vulkan --enable-jni --enable-mediacodec --enable-zlib \
 --enable-protocol=file,pipe,fd --enable-demuxer=mov,matroska,mp3,aac,flac,wav,ogg,avi,mpegts,gif,image2,image_png_pipe,image_jpeg_pipe,image_webp_pipe,image_bmp_pipe,rawvideo,concat,pcm_s16le,flv,amr \
 --enable-muxer=pcm_f32le,mp4,mov,matroska,webm,gif,wav,flac,ipod,rawvideo,image2,pcm_s16le,pcm_s8,null,ogg \
 --enable-decoder=h264,hevc,vp8,vp9,av1,mpeg4,mpeg2video,h263,mjpeg,png,webp,gif,bmp,aac,aac_latm,mp3,mp3float,flac,vorbis,opus,alac,ac3,eac3,amrnb,amrwb,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s32le,pcm_f32le,pcm_u8,rawvideo,h264_mediacodec,hevc_mediacodec,vp9_mediacodec,av1_mediacodec \
 --enable-encoder=h264_mediacodec,hevc_mediacodec,vp9_mediacodec,av1_mediacodec,mpeg4,aac,flac,pcm_s16le,pcm_s8,rawvideo,png,mjpeg,gif,wrapped_avframe \
 --enable-parser=h264,hevc,vp8,vp9,av1,mpeg4video,mpegaudio,aac,aac_latm,flac,opus,vorbis,png,mjpeg,webp,gif,ac3,h263,mpegvideo \
 --enable-bsf=aac_adtstoasc,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata,vp9_superframe,vp9_superframe_split,av1_frame_split,h264_metadata,hevc_metadata,null \
 --enable-filters --disable-filter=drawtext,subtitles,ass >configure.log
nice make -j4 ffmpeg >make.log 2>&1
ls -la ffmpeg
