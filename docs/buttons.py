"""Кнопки завантаження для README: docs/buttons.py. Потрібні fonttools і rsvg-convert."""
import subprocess, pathlib
D=str(pathlib.Path(__file__).parent)
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
A=D+'/../assets/'
FN={w:TTFont(A+f'ui-{w}.ttf') for w in (400,600)}
def text(s,x,y,size,w,col):
    f=FN[w]; gs=f.getGlyphSet(); cm=f.getBestCmap(); k=size/f['head'].unitsPerEm; o=''; p=0
    for c in s:
        g=cm[ord(c)]; pen=SVGPathPen(gs); gs[g].draw(pen); o+=f'<path transform="translate({p},0)" d="{pen.getCommands()}"/>'; p+=gs[g].width
    return f'<g fill="{col}" transform="translate({x},{y}) scale({k},{-k})">{o}</g>', p*k
K='#1B1B1D'
S=f'fill="none" stroke="{K}" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"'
# Власні піктограми 80x80, без чужих логотипів
I={
'arrow':f'<g {S.replace('"7"','"10"')}><path d="M40 8v42M22 34l18 18 18-18M10 72h60"/></g>',
'win':f'<g {S}><rect x="8" y="12" width="64" height="56" rx="8"/><path d="M8 28h64"/></g><g fill="{K}"><circle cx="19" cy="20.5" r="3"/><circle cx="29" cy="20.5" r="3"/></g>',
'deb':f'<g {S}><path d="M40 8l30 15v34L40 72 10 57V23z"/><path d="M10 23l30 15 30-15M40 38v34M25 15.5l30 15"/></g>',
'app':f'<g {S}><rect x="8" y="12" width="64" height="56" rx="8"/><path d="M22 30l11 10-11 10M42 52h16"/></g>',
'mac':f'<g {S}><rect x="16" y="14" width="48" height="38" rx="6"/><path d="M10 66h60"/></g>',
'imac':f'<g {S}><rect x="8" y="10" width="64" height="44" rx="6"/><path d="M40 54v14M26 70h28"/></g>',
'phone':f'<g {S}><rect x="20" y="6" width="40" height="68" rx="9"/><path d="M35 62h10"/></g>',
'pad':f'<g {S}><path d="M34 70H14a8 8 0 0 1-8-8V16a8 8 0 0 1 8-8h38a8 8 0 0 1 8 8v8"/><rect x="44" y="34" width="30" height="40" rx="7"/></g>'}
B=[('windows','win','Windows','Free, about 50 MB, no admin rights','Windows','10 and 11, no admin rights'),
('linux-deb','deb','Linux','.deb for Ubuntu, Debian, Mint','Linux .deb','Ubuntu, Debian, Mint'),
('linux-appimage','app','Linux','AppImage for any other system','Linux AppImage','Any other system'),
('mac-arm','mac','Mac','Apple silicon, M1 and newer','Mac Apple silicon','M1 and newer'),
('mac-intel','imac','Mac','Intel, macOS 11 and newer','Mac Intel','macOS 11 and newer'),
('android','phone','Android','Android 8 and newer','Android','Android 8 and newer'),
('android-cad','phone','Android','STEP, IGES, SLDPRT and other CAD','Shybka CAD for Android','STEP, IGES, SLDPRT'),
('ios','pad','iPhone','And iPad, via AltStore or Sideloadly','iPhone, iPad','Via AltStore or Sideloadly')]
def make(out,left,title,sub,right=None,fill='#FFCC00'):
    # Довга назва трохи менша, щоб не дістала до піктограми.
    size=min(50,50*455/text(title,0,0,50,600,K)[1])
    t,w=text(title,160,75,size,600,K); s,w2=text(sub,160,124,31,400,K); assert max(w,w2)+160<(740 if not right else 650),(title,w,w2)
    r=f'<g transform="translate(628,44)">{I[right]}</g>' if right else ''
    svg=f'<svg xmlns="http://www.w3.org/2000/svg" width="760" height="168"><rect x="4" y="4" width="752" height="160" rx="32" fill="{fill}"/><g transform="translate(52,44)">{I[left]}</g>{t}{s}{r}</svg>'
    subprocess.run(['rsvg-convert','-o',out],input=svg.encode(),check=True)
UK={'windows':'10 та 11, без прав адміна','linux-deb':'Ubuntu, Debian, Mint','linux-appimage':'Будь-яка інша система','mac-arm':'M1 і новіші','mac-intel':'macOS 11 і новіші','android':'Android 8 і новіший','android-cad':'STEP, IGES, SLDPRT','ios':'Через AltStore чи Sideloadly'}
for k,i,a,sa,b,sb in B:
    n='download' if k=='windows' else 'get-'+k
    # «Шибка КАД» синя, як її значок.
    c='#4BA3F5' if k=='android-cad' else '#FFCC00'
    make(f'{D}/{n}.png','arrow',b,sb,i,c); make(f'{D}/{n}.uk.png','arrow','Шибка КАД для Android' if k=='android-cad' else b,UK[k],i,c)
