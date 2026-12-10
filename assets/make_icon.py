"""Logo du Centre : carré bleu nuit arrondi, trois curseurs (écran ambré, son bleu, jeu vert).
Usage : py -3 assets/make_icon.py"""
from pathlib import Path
from PIL import Image, ImageDraw
NAVY=(19,34,58,255); TRACK=(60,80,110,255)
KNOBS=[((242,184,75,255),0.70),((111,168,255,255),0.38),((90,200,140,255),0.58)]
def draw(px):
    S=4*px; img=Image.new("RGBA",(S,S),(0,0,0,0)); d=ImageDraw.Draw(img); k=S/1024
    s=lambda v:int(v*k)
    d.rounded_rectangle([s(24),s(24),s(1000),s(1000)],radius=s(200),fill=NAVY)
    for i,(c,x) in enumerate(KNOBS):
        y=280+i*230
        d.rounded_rectangle([s(190),s(y-28),s(834),s(y+28)],radius=s(28),fill=TRACK)
        d.rounded_rectangle([s(190),s(y-28),s(190+644*x),s(y+28)],radius=s(28),fill=c)
        cx=190+644*x
        d.ellipse([s(cx-80),s(y-80),s(cx+80),s(y+80)],fill=c)
    return img.resize((px,px),Image.LANCZOS)
here=Path(__file__).parent
draw(256).save(here/"icon.png"); draw(64).save(here/"icon64.png")
draw(256).save(here/"icon.ico",sizes=[(16,16),(24,24),(32,32),(48,48),(64,64),(128,128),(256,256)])
