#!/bin/bash
# The README's picture of the map of computers and phones, from the real window of a build: a card with round corners.
#
#   MAP_PICTURES=/tmp/map MAP_ONLY=rest-4-2 cargo test --test bridges -- --ignored pictures_of_the_map
#   tools/readme/map.sh /tmp/map docs/images
#
# The network on it is one that nobody has. Take the pictures on a Mac, whose letters the others have. It needs ffmpeg.
set -euo pipefail
from=$1 images=$2
for theme in dark light; do
  window=$from/rest-4-2-1280-$theme.png
  ground=$(ffmpeg -v error -i "$window" -vf crop=1:1:640:240 -frames:v 1 -f rawvideo -pix_fmt rgb24 - | xxd -p)
  ink=255 part=0.16
  [ "$theme" = dark ] || { ink=0; part=0.14; }
  # How far a pixel is outside of the card's edge, and that edge drawn just inside of it.
  out="hypot(max(abs(X+.5-W/2)-(W/2-32),0),max(abs(Y+.5-H/2)-(H/2-32),0))+min(max(abs(X+.5-W/2)-(W/2-32),abs(Y+.5-H/2)-(H/2-32)),0)-32"
  edge="$ink,$part*clip(($out)+2.5,0,1)"
  card="r='lerp(r(X,Y),$edge)':g='lerp(g(X,Y),$edge)':b='lerp(b(X,Y),$edge)':a='255*clip(0.5-($out),0,1)'"
  ffmpeg -v error -y -i "$window" -vf "crop=1760:772:633:238,pad=1760:804:0:32:color=0x$ground,format=gbrap,geq=$card,format=rgba" -frames:v 1 -compression_level 100 "$images/map-$theme.png"
done
