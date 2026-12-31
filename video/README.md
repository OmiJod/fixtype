# FixType launch video

`fixtype-launch.mp4` is the finished video: 24.5 seconds, 1920×1080, with sound.
`fixtype-launch.jpg` is its cover picture. It is also the video's first frame, so
sites that show the first frame before playing show the popup.

- `brag-plan.md`: the idea and the scenes.
- `share-copy.txt`: a caption to post with it.
- `composition/`: the source. `index.html` is the picture, `make_soundtrack.py` the sound.

## Make it again

You need Node.js 22, FFmpeg, Python with numpy, and Windows, because the text uses
Windows' own Segoe UI font. The font file is not included here. Rendering also needs
an internet connection, to load the GSAP animation library.

```powershell
cd video/composition
python make_soundtrack.py
npx hyperframes@0.8.185 check
npx hyperframes@0.8.185 render --quality high --output ../render.draft.mp4
cd ..
ffmpeg -y -ss 10 -i render.draft.mp4 -vf scale=in_color_matrix=bt709:out_color_matrix=bt601:out_range=pc -frames:v 1 -q:v 2 fixtype-launch.jpg
ffmpeg -y -i render.draft.mp4 -ss 10 -i render.draft.mp4 -filter_complex "[0:v][1:v]overlay=0:0:enable='eq(n,0)'[v]" -map "[v]" -map 0:a -c:v libx264 -crf 18 -preset slow -pix_fmt yuv420p -c:a copy -movflags +faststart fixtype-launch.mp4
```

## Sound credits

- The music is made from scratch by `make_soundtrack.py`. It uses no recordings.
- Clicks and impacts: [Kenney](https://kenney.nl), CC0.
- Key presses: [Keyboard Soundpack #1](https://opengameart.org/content/keyboard-soundpack-1-typing-and-single-keystrokes)
  by unicae_games, CC0.
