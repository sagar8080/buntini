import type { CatCoat, PetLook } from './types';
import { eyeColors } from './petOptions';
import { luminance, mix } from './themes';

export interface Coat {
  base: string; shade: string; outline: string; belly: string; ear: string; nose: string; whisker: string;
  marks?: string; patchA?: string; patchB?: string; point?: string; blush: number;
}

export const palettes: Record<CatCoat, Coat> = {
  ginger: { base: '#F6AA5E', shade: '#E2843D', outline: '#9A5126', belly: '#FFF1DC', ear: '#F7B3A6', nose: '#F08A98', whisker: '#9A5126', marks: '#D46F2D', blush: .38 },
  gray: { base: '#A9B1BE', shade: '#8A93A2', outline: '#4E5563', belly: '#F2F3F6', ear: '#F2B8B5', nose: '#E58C9A', whisker: '#4E5563', marks: '#6E7787', blush: .38 },
  black: { base: '#3E3B45', shade: '#2B2930', outline: '#141217', belly: '#57515F', ear: '#C98A93', nose: '#7A505D', whisker: '#CFCAD6', blush: .24 },
  white: { base: '#FFFDF8', shade: '#ECE5DB', outline: '#A99E92', belly: '#FFFFFF', ear: '#F7B9B6', nose: '#F08A98', whisker: '#B3A79B', blush: .42 },
  tuxedo: { base: '#37343D', shade: '#27252C', outline: '#141217', belly: '#FFFFFF', ear: '#C98A93', nose: '#F09AA6', whisker: '#D8D3DE', blush: .3 },
  calico: { base: '#FFFBF4', shade: '#EDE4D8', outline: '#9C8D7E', belly: '#FFFFFF', ear: '#F7B9B6', nose: '#F08A98', whisker: '#A8998A', patchA: '#EF9B4E', patchB: '#433D44', blush: .4 },
  siamese: { base: '#F6ECDC', shade: '#E4D3BB', outline: '#7A5A45', belly: '#FBF5EC', ear: '#8A6352', nose: '#5E4032', whisker: '#7A5A45', point: '#5E4032', blush: .3 },
};

const flowers: [number, number][] = [[66, 69], [77, 62], [90, 59], [103, 62], [114, 69]];
const ink = '#2A2230';

/* Seated, round-headed kitten. Coat, eyes and accessory come from the saved look;
   state reactions are CSS-driven so the SVG stays static and cheap to render.
   Light comes from the upper left. Shading is gradients only (no filters), so a
   moving cat costs no more to draw than a still one. A still icon (`alive` false: reply
   avatars, swatches) leaves out what only a living cat shows: walking, its toy, emotes
   and the faces its moods and habits make. A long conversation draws one per reply. */
export type CatPose = 'sit' | 'walk' | 'leap';

export default function Cat({ id, look, pose = 'sit', alive = true }: { id: string; look: PetLook; pose?: CatPose; alive?: boolean }) {
  const url = (name: string) => `url(#${id}-${name})`;
  const coatName = Object.hasOwn(palettes, look.coat) ? look.coat : 'ginger';
  const coat = palettes[coatName];
  const accent = look.accent;
  const tabby = coatName === 'ginger' || coatName === 'gray';
  const leftIris = look.eyes === 'odd' ? eyeColors.blue : eyeColors[look.eyes];
  const rightIris = look.eyes === 'odd' ? eyeColors.amber : eyeColors[look.eyes];
  const tail = coat.point ?? coat.patchB ?? coat.base;
  const paws = coatName === 'tuxedo' ? coat.belly : coat.point ?? coat.base;
  const leftEar = coat.point ?? coat.patchA ?? coat.base;
  const rightEar = coat.point ?? coat.patchB ?? coat.base;
  // Shadow tones lean toward the outline rather than grey, so a ginger shades to rust.
  const deep = coatName === 'white' ? '#B6ADB8' : mix(coat.shade, coat.outline, .44);
  const dark = luminance(coat.base) < .12;
  const mouthLine = coatName === 'siamese' ? '#F9CEAD' : coatName === 'black' ? '#F5DCD1' : mix(coat.outline, ink, .4);
  const tuft = mix(coat.belly, '#ffffff', .5);
  // Far legs sit in shadow but keep their colour: a Siamese's points, a tuxedo's white socks.
  const farLeg = coat.point ? mix(coat.point, coat.outline, .25) : coat.shade;
  const farPaw = mix(paws, coat.outline, .25);
  const lids = coatName === 'black' || coatName === 'tuxedo' ? '#F4E9DA' : coatName === 'siamese' ? '#2E1F18' : mix(coat.outline, ink, .32);
  // Reflected light along the upper contour keeps dark fur visible on dark wallpaper.
  const edge = url('edge');
  const rim = dark ? mix(coat.base, '#E5DBFF', .4) : mix(coat.outline, coat.base, .18);
  const contour = dark ? mix(coat.base, '#B9B1CD', .21) : mix(coat.outline, ink, .21);
  const legEdge = dark ? mix(coat.base, '#B9B1CD', .14) : coat.outline;
  const line = { stroke: edge, strokeWidth: 1.95, strokeLinejoin: 'round' as const };
  // A 3.6-wide outline under the fills leaves 1.8 visible around the legs.
  // Use a single outline colour on joints that rotate away from the body gradient.
  const paint = (outline: boolean, color: string, tone = edge) => outline ? { fill: tone, stroke: tone, strokeWidth: 3.6, strokeLinejoin: 'round' as const } : { fill: color };

  // A walking leg is jointed: the upper leg turns at the hip (x, 131), the lower leg at
  // the knee and the paw at the ankle, so a step can plant, push, fold and reach.
  // Each joint sits at its group's origin; petKinematics.ts drives all three groups.
  // Legs are drawn in two layers, outline underneath and fill on top (see `paint`), so
  // the joints, and the near legs' tops, merge into one silhouette without seams.
  const leg = (x: number, joint: 'nf' | 'nb' | 'ff' | 'fb', end: 'front' | 'back', far: boolean, outline: boolean) => {
    const fill = url(far ? 'leg-far' : 'leg');
    const pawFill = far ? farPaw : url('paw');
    return <g transform={`translate(${x} 131)`} key={joint}>
      <g className={`walk-leg leg-${joint} ${end}`}>
        <path d="M-8.3 -4C-7 -9 7 -9 8.3 -4Q10 4 6 13.2C5 17 -5 17 -6 13.2Q-10 4 -8.3 -4Z" {...paint(outline, fill, legEdge)} />
        <g transform="translate(0 14)"><g className="walk-shin">
          <path d="M-5.4 -2.6Q0 -5 5.4 -2.6Q6.2 4 4.7 13Q0 15 -4.7 13Q-6.2 4 -5.4 -2.6Z" {...paint(outline, fill, legEdge)} />
          <g transform="translate(0 13)"><g className="walk-paw">
            <path d="M-8.6 1C-8.6 -2.5 -5 -4.5 -1 -4.5C3 -4.5 5.7 -2.8 5.7 .6C5.7 4 2.7 5.4 -1.5 5.4C-6 5.4 -8.6 4.4 -8.6 1Z" {...paint(outline, pawFill, legEdge)} />
            {!outline && !far && <path d="M-5.4 1.7Q-6.4 3 -5.5 4.6M-2.2 2Q-3 3.4 -2.3 5" stroke={coat.outline} strokeWidth="1" strokeLinecap="round" strokeOpacity=".5" />}
          </g></g>
        </g></g>
      </g>
    </g>;
  };
  const torso = 'M78 104C84 95 95 94 107 101C120 108 124 99 138 105C149 110 153 122 149 134C145 146 136 148 125 144Q115 142 103 145C92 148 82 143 80 136L77 137Q76 135 77 131L74 132Q77 126 76 120C74 114 75 109 78 104Z';
  const body = 'M68 109C65 117 59 121 59 129Q59 131 57 133C48 140 49 158 64 160Q90 165 116 160C131 158 132 140 123 133Q121 131 121 129C121 121 115 117 112 109Z';
  const head = 'M49 93C49 74 61 60 80 56Q87 55 92 50Q93 53 91 55Q96 54 100 52L98 56C117 58 131 73 131 93Q131 97 135 100L131 101Q132 105 135 107L128 108C122 121 107 127 90 127C73 127 58 121 52 108L45 107Q48 105 49 101L45 100Q49 97 49 93Z';
  const sitTail = 'M108 145C122 147 140 145 140 135C140 130 134 132 133 126C131 116 144 112 152 119C164 129 158 149 143 156Q130 163 108 161Z';
  const tailBase = 'M144 121C159 119 170 103 162 90', tailTip = 'M162 90C159 85 152 85 151 91';
  const outerEar = 'M52 82C46 71 44 49 49 39C53 31 72 47 82 59L74 81Z';
  const ear = (fill: string) => <>
    <path d={outerEar} fill={fill} {...line} />
    <path d={outerEar} fill={url('ear-tip')} />
    <path d="M54 73C50 63 50 51 52 43C59 44 69 54 74 62Z" fill={url('inner-ear')} />
    <path d="M53 44Q61 48 66 56Q59 50 53 50Q52 57 53 62Q51 54 53 44Z" fill={coat.outline} fillOpacity=".26" />
    <path d="M55 73Q57 68 53 61Q57 62 60 66Q59 60 56 56Q64 58 67 65L61 73Z" fill={tuft} fillOpacity=".9" />
  </>;
  // Clip the moving pupil and the upper lid to the same iris. Keep the window
  // reflection still as the pupil turns, including at the extremes of a glance.
  const eye = (cx: number, side: 'left' | 'right') => <g className={`cat-eye cat-eye-${side}`}>
    <ellipse cx={cx} cy="94" rx="9.6" ry="10.3" fill={url(`iris-${side}`)} />
    <g clipPath={url(`eye-${side}`)}>
      <g className="cat-look"><g className="cat-pupil">
        <ellipse cx={cx} cy="93.1" rx="6.1" ry="7.65" fill={url('pupil')} />
      </g></g>
      <path d={`M${cx - 10} 93Q${cx} 86 ${cx + 10} 93V82H${cx - 10}Z`} fill="#170F25" fillOpacity=".28" />
      <ellipse cx={cx - 3.4} cy="89.4" rx="2.65" ry="2.7" fill="white" />
      <ellipse cx={cx + 4.7} cy="88.6" rx="1.85" ry=".95" fill="#FFFDF6" fillOpacity=".23" />
      <circle cx={cx + 3.8} cy="98.5" r="1.35" fill="#FFF8DD" />
      <path d={`M${cx - 5.7} 100Q${cx - 2.4} 103.3 ${cx + 2} 102`} stroke="#FFF3D1" strokeOpacity=".65" strokeWidth="1.3" strokeLinecap="round" />
      {alive && <g className={`cat-lid cat-lid-${side}`}>
        <path d={`M${cx - 11} 70H${cx + 11}V92Q${cx} 99 ${cx - 11} 92Z`} fill={url('head')} />
        <path d={`M${cx + 11} 92Q${cx} 99 ${cx - 11} 92`} stroke={ink} strokeWidth="2.2" strokeLinecap="round" />
      </g>}
    </g>
    <ellipse cx={cx} cy="94" rx="9.6" ry="10.3" stroke={ink} strokeWidth="1.35" />
    <path d={`M${cx - 9.4} 92C${cx - 8} 81 ${cx + 7.5} 80 ${cx + 9.4} 92`} stroke={ink} strokeWidth="2.25" strokeLinecap="round" />
  </g>;
  const star = (x: number, y: number, r: number) => `M${x} ${y - r}Q${x} ${y} ${x + r} ${y}Q${x} ${y} ${x} ${y + r}Q${x} ${y} ${x - r} ${y}Q${x} ${y} ${x} ${y - r}Z`;
  const iris = (name: string, color: string) => <radialGradient id={`${id}-iris-${name}`} cx=".5" cy=".85" r=".76">
    <stop stopColor={mix(color, '#FFF4C7', .48)} />
    <stop offset=".38" stopColor={color} />
    <stop offset=".76" stopColor={mix(color, ink, .55)} />
    <stop offset="1" stopColor={ink} />
  </radialGradient>;

  return <svg viewBox="0 0 180 180" fill="none" xmlns="http://www.w3.org/2000/svg" className={`cat cat--${pose}`}>
    <defs>
      <linearGradient id={`${id}-edge`} x1="62" y1="52" x2="124" y2="160" gradientUnits="userSpaceOnUse"><stop stopColor={rim} /><stop offset=".72" stopColor={contour} /></linearGradient>
      {/* Head and seated body: a sheen at the top left, then form shading laid over the
          markings so patches and stripes curve with the body too. */}
      <radialGradient id={`${id}-head`} cx="76" cy="70" r="48" gradientUnits="userSpaceOnUse"><stop stopColor={mix(coat.base, '#ffffff', dark ? .15 : .3)} /><stop offset="1" stopColor={coat.base} /></radialGradient>
      <radialGradient id={`${id}-head-form`} cx="83" cy="80" r="50" gradientUnits="userSpaceOnUse"><stop offset=".47" stopColor={deep} stopOpacity="0" /><stop offset=".9" stopColor={deep} stopOpacity=".57" /><stop offset="1" stopColor={deep} stopOpacity=".37" /></radialGradient>
      {/* The top of the body sits in the head's shadow. */}
      <clipPath id={`${id}-body-clip`}><path d={body} /></clipPath>
      {tabby && <clipPath id={`${id}-tail-clip`}><path d={sitTail} /></clipPath>}
      <linearGradient id={`${id}-body`} x1="0" y1="110" x2="0" y2="163" gradientUnits="userSpaceOnUse">
        <stop stopColor={deep} /><stop offset=".44" stopColor={coat.base} /><stop offset="1" stopColor={coat.shade} />
      </linearGradient>
      <radialGradient id={`${id}-body-form`} cx="86" cy="134" r="42" gradientUnits="userSpaceOnUse">
        <stop offset=".53" stopColor={deep} stopOpacity=".65" /><stop offset=".78" stopColor={deep} stopOpacity="0" /><stop offset="1" stopColor={contour} stopOpacity=".32" />
      </radialGradient>
      <linearGradient id={`${id}-bib`} x1="0" y1="116" x2="0" y2="150" gradientUnits="userSpaceOnUse">
        <stop stopColor={mix(coat.belly, deep, .48)} /><stop offset=".46" stopColor={coat.belly} /><stop offset="1" stopColor={mix(coat.belly, coat.shade, .36)} />
      </linearGradient>
      <linearGradient id={`${id}-sleeve`} x1="0" y1="0" x2="0" y2="1">
        <stop stopColor={coat.base} stopOpacity="0" /><stop offset=".6" stopColor={coat.base} /><stop offset="1" stopColor={coat.shade} />
      </linearGradient>
      <linearGradient id={`${id}-ruff`} x1="0" y1="124.5" x2="0" y2="129" gradientUnits="userSpaceOnUse"><stop stopColor={coat.belly} stopOpacity="0" /><stop offset="1" stopColor={coat.belly} /></linearGradient>
      <radialGradient id={`${id}-muzzle`} cx=".5" cy=".5" r=".58"><stop stopColor={coat.belly} /><stop offset=".74" stopColor={coat.belly} /><stop offset="1" stopColor={coat.belly} stopOpacity="0" /></radialGradient>
      <radialGradient id={`${id}-mask`} cy=".5"><stop stopColor={coat.point} stopOpacity=".95" /><stop offset=".4" stopColor={coat.point} stopOpacity=".82" /><stop offset=".75" stopColor={coat.point} stopOpacity=".38" /><stop offset="1" stopColor={coat.point} stopOpacity="0" /></radialGradient>
      <radialGradient id={`${id}-blush`}><stop stopColor="#FF8DA1" stopOpacity={Math.min(1, coat.blush * 1.6)} /><stop offset="1" stopColor="#FF8DA1" stopOpacity="0" /></radialGradient>
      {iris('left', leftIris)}{iris('right', rightIris)}
      <linearGradient id={`${id}-pupil`} x1="0" y1="0" x2="0" y2="1">
        <stop stopColor="#382C41" /><stop offset=".64" stopColor="#1B1523" /><stop offset="1" stopColor="#362739" />
      </linearGradient>
      <clipPath id={`${id}-eye-left`}><ellipse cx="73" cy="94" rx="9.6" ry="10.3" /></clipPath>
      <clipPath id={`${id}-eye-right`}><ellipse cx="107" cy="94" rx="9.6" ry="10.3" /></clipPath>
      <linearGradient id={`${id}-nose`} x1="0" y1="0" x2="0" y2="1"><stop stopColor={mix(coat.nose, '#ffffff', .13)} /><stop offset="1" stopColor={mix(coat.nose, '#94374D', .5)} /></linearGradient>
      <linearGradient id={`${id}-ear-tip`} x1="54" y1="38" x2="64" y2="74" gradientUnits="userSpaceOnUse"><stop stopColor="#fff" stopOpacity=".3" /><stop offset=".4" stopColor={coat.outline} stopOpacity="0" /><stop offset="1" stopColor={coat.outline} stopOpacity=".32" /></linearGradient>
      <linearGradient id={`${id}-inner-ear`} x1="0" y1="43" x2="0" y2="69" gradientUnits="userSpaceOnUse"><stop stopColor={mix(coat.ear, '#A0444E', .45)} /><stop offset="1" stopColor={coat.ear} /></linearGradient>
      <linearGradient id={`${id}-chest`} x1="0" y1="111" x2="0" y2="160" gradientUnits="userSpaceOnUse">
        <stop stopColor={deep} /><stop offset=".42" stopColor={coat.base} /><stop offset="1" stopColor={mix(coat.base, coat.outline, .24)} />
      </linearGradient>
      <radialGradient id={`${id}-paw`} cx=".41" cy=".29" r=".75">
        <stop stopColor={mix(paws, '#ffffff', dark ? .09 : .28)} /><stop offset=".6" stopColor={paws} /><stop offset="1" stopColor={mix(paws, coat.point ? ink : deep, .48)} />
      </radialGradient>
      {look.accessory === 'bandana' && <linearGradient id={`${id}-cloth`} x1="0" y1="0" x2=".8" y2="1">
        <stop stopColor={mix(accent, ink, .27)} /><stop offset=".43" stopColor={accent} /><stop offset="1" stopColor={mix(accent, '#932C31', .28)} />
      </linearGradient>}
      {/* Tails darken where they tuck in behind the body. */}
      <linearGradient id={`${id}-tail`} x1="112" y1="156" x2="140" y2="104" gradientUnits="userSpaceOnUse"><stop stopColor={mix(tail, coat.outline, .35)} /><stop offset=".4" stopColor={tail} /><stop offset="1" stopColor={mix(tail, '#ffffff', .1)} /></linearGradient>
      <radialGradient id={`${id}-tail-form`} gradientUnits="userSpaceOnUse" cx="125" cy="131" r="33">
        <stop offset=".5" stopColor={contour} stopOpacity=".55" />
        <stop offset=".8" stopColor={contour} stopOpacity="0" />
        <stop offset="1" stopColor={contour} stopOpacity=".28" />
      </radialGradient>
      <radialGradient id={`${id}-shadow`}><stop stopColor="#1D1720" stopOpacity=".3" /><stop offset=".55" stopColor="#1D1720" stopOpacity=".15" /><stop offset="1" stopColor="#1D1720" stopOpacity="0" /></radialGradient>
      <radialGradient id={`${id}-bell`} cx=".36" cy=".3" r=".75"><stop stopColor="#FFF1B0" /><stop offset=".45" stopColor="#F6C945" /><stop offset="1" stopColor="#C9921F" /></radialGradient>
      {alive && <>
      <linearGradient id={`${id}-tongue`} x1="0" y1="0" x2="0" y2="1"><stop stopColor="#D9607A" /><stop offset=".45" stopColor="#F27D93" /><stop offset="1" stopColor="#FF9DB0" /></linearGradient>
      <clipPath id={`${id}-torso-clip`}><path d={torso} /></clipPath>
      <linearGradient id={`${id}-walk-tail`} x1="150" y1="124" x2="160" y2="84" gradientUnits="userSpaceOnUse"><stop stopColor={mix(tail, coat.outline, .25)} /><stop offset=".45" stopColor={tail} /><stop offset="1" stopColor={mix(tail, '#ffffff', .1)} /></linearGradient>
      <linearGradient id={`${id}-coat`} x1="0" y1="106" x2="0" y2="146" gradientUnits="userSpaceOnUse"><stop stopColor={mix(coat.base, '#ffffff', .16)} /><stop offset=".35" stopColor={coat.base} /><stop offset=".75" stopColor={coat.base} /><stop offset="1" stopColor={coat.shade} /></linearGradient>
      <radialGradient id={`${id}-torso-form`} cx="111" cy="119" r="40" gradientUnits="userSpaceOnUse"><stop offset=".54" stopColor={deep} stopOpacity="0" /><stop offset="1" stopColor={deep} stopOpacity=".4" /></radialGradient>
      <radialGradient id={`${id}-neck`} cx="95" cy="113" r="31" gradientUnits="userSpaceOnUse"><stop stopColor={coat.outline} stopOpacity=".3" /><stop offset="1" stopColor={coat.outline} stopOpacity="0" /></radialGradient>
      <linearGradient id={`${id}-leg`} x1="0" y1="0" x2="1" y2="0"><stop stopColor={coat.point ?? coat.base} /><stop offset=".65" stopColor={coat.point ?? coat.base} /><stop offset="1" stopColor={coat.point ? mix(coat.point, ink, .35) : coat.shade} /></linearGradient>
      <linearGradient id={`${id}-leg-far`} x1="0" y1="0" x2="1" y2="0"><stop stopColor={farLeg} /><stop offset="1" stopColor={mix(farLeg, coat.outline, .3)} /></linearGradient>
      <linearGradient id={`${id}-belly`} x1="91" y1="0" x2="130" y2="0" gradientUnits="userSpaceOnUse"><stop stopColor={coat.belly} /><stop offset=".4" stopColor={coat.belly} /><stop offset="1" stopColor={coat.belly} stopOpacity="0" /></linearGradient>
      <radialGradient id={`${id}-yarn`} cx=".38" cy=".32" r=".75"><stop stopColor={mix(accent, '#ffffff', .35)} /><stop offset=".5" stopColor={accent} /><stop offset="1" stopColor={mix(accent, '#1D1720', .35)} /></radialGradient>
      <linearGradient id={`${id}-heart`} x1="0" y1="0" x2="0" y2="1"><stop stopColor="#FF9BB0" /><stop offset="1" stopColor="#F0577A" /></linearGradient>
      </>}
    </defs>
    {/* Soft shadows: a wide one under the cat and a darker one where the paws touch down. */}
    <g className="pet-shadow cat-sit-shadow"><ellipse cx="90" cy="165" rx="44" ry="7" fill={url('shadow')} /><ellipse cx="90" cy="164" rx="34" ry="3.6" fill={url('shadow')} /></g>
    {alive && <g className="pet-shadow cat-walk-shadow"><ellipse className="cat-travel" cx="110" cy="165" rx="51" ry="7" fill={url('shadow')} /></g>}
    <g className="pet-body">
      {/* Seated body. While walking it fades out and the walking body below fades in;
          the head never changes, so switching poses reads as the cat getting up. */}
      <g className="cat-sit">
      <g className="cat-tail">
        <path d={sitTail} fill={url('tail')} />
        {tabby && <g clipPath={url('tail-clip')}>
          <path d="M129 142Q135 157 145 161M139 137Q148 144 160 139M141 131Q152 132 157 121" stroke={coat.marks} strokeWidth="5.2" />
          <path d="M130 113H154Q142 118 143 132H130Z" fill={tuft} />
        </g>}
        <path d={sitTail} fill={url('tail-form')} />
        <path d="M138 120Q144 115 150 121" stroke="#fff" strokeWidth="2" strokeLinecap="round" opacity=".38" />
        <path d={sitTail} {...line} />
      </g>

      {/* One silhouette from the shoulders to the rounded haunches. */}
      <path d={body} fill={url('body')} />
      <g clipPath={url('body-clip')}>
        {coatName === 'calico' && <>
          <path d="M49 121Q67 119 66 131C65 141 73 141 69 151Q62 160 49 154Z" fill={coat.patchA} />
          <path d="M131 115C106 118 119 130 112 136C104 145 121 157 131 152Z" fill={coat.patchB} />
        </>}
        {tabby && <path d="M56 124Q61 130 70 130Q64 134 55 130ZM52 134Q60 140 67 139Q62 144 52 141ZM51 144Q57 149 64 149Q59 153 51 151ZM124 124Q119 130 110 130Q116 134 125 130ZM128 134Q120 140 113 139Q118 144 128 141ZM129 144Q123 149 116 149Q121 153 129 151Z" fill={coat.marks} />}
        <path d={body} fill={url('body-form')} />
        <path d="M54 146Q54 140 59 137M126 146Q126 140 121 137" stroke="#fff" strokeOpacity={dark ? .12 : .28} strokeWidth="2.2" strokeLinecap="round" />
      </g>
      <path d={body} {...line} />
      {/* The hind toes sit in front of the thighs but behind the two mittens. */}
      <g className="cat-paw cat-hind-paw">
        {([-1, 1] as const).map(side => <g key={side} transform={side < 0 ? undefined : 'translate(180 0) scale(-1 1)'}>
          <path d="M57 156C59 151 69 150 74 154L76 162C69 165 54 165 57 156Z" fill={url('paw')} />
          <path d="M62 152C53 154 53 167 75 162" stroke={edge} strokeWidth="1.8" strokeLinecap="round" />
          <path d="M60 162Q59 160 61 158" stroke={coat.outline} strokeOpacity=".65" strokeWidth="1.25" strokeLinecap="round" />
        </g>)}
      </g>

      {/* A soft chest bridges the chin and the belly, including when asleep. */}
      <path d="M69 111C65 119 60 130 64 143C67 153 75 160 90 160C105 160 113 153 116 143C120 130 115 119 111 111Z" fill={url('chest')} />
      <path d="M68 115Q90 123 112 115C114 127 109 135 104 138L104 135Q101 143 96 145L96 142Q94 146 90 148Q86 146 84 142L84 145Q79 143 76 135L76 138C71 135 66 127 68 115Z" fill={url('bib')} />
      {([-1, 1] as const).map(side => <g key={side} className={side < 0 ? 'cat-paw cat-paw-left' : 'cat-paw cat-paw-right'}>
        <g transform={side < 0 ? undefined : 'translate(180 0) scale(-1 1)'}>
          <path d="M67 133C63 140 65 149 68 154Q78 160 87 154L86 144" fill={url('sleeve')} />
          <path d="M66 135Q63 142 67 151M85 147L85 150" stroke={contour} strokeWidth="1.6" strokeOpacity=".76" strokeLinecap="round" />
          <path d="M67 151C70 148 76 147 80 148C86 148 89 152 89 157C89 162 84 164 77 164C68 164 64 162 64 157Q64 153 67 151Z" fill={url('paw')} />
          <path d="M71 149C62 151 60 164 76 164H79C90 164 92 155 85 150" stroke={edge} strokeWidth="1.85" strokeLinecap="round" />
          <path d="M71.5 163Q70 160 72.5 158.5M80 163.5Q81 160 79 158.5" stroke={coat.outline} strokeWidth="1.35" strokeLinecap="round" opacity=".72" />
          <path d="M69 154Q71 151.5 74.5 151.4" stroke="#fff" strokeWidth="1.6" strokeOpacity={dark ? .18 : .4} strokeLinecap="round" />
        </g>
      </g>)}
      </g>

      {/* Walking body, side-on behind the head: far legs, tail, torso, near legs. */}
      {alive && <g className="cat-travel"><g className="cat-walkbody">
        {[true, false].map(outline => <g key={String(outline)}>{leg(105, 'ff', 'front', true, outline)}{leg(140, 'fb', 'back', true, outline)}</g>)}
        {/* Tail, near legs and torso share one outline: every outline goes down
            first, then every fill, so the parts merge into a single body with no seams. */}
        {[true, false].map(outline => <g key={String(outline)}>
          <g className="walk-tail">
            <path d={tailBase} stroke={outline ? edge : url('walk-tail')} strokeWidth={outline ? 18 : 14.4} strokeLinecap="round" />
            {tabby && !outline && <path d={tailBase} stroke={coat.marks} strokeWidth="14.4" strokeDasharray="5 7" strokeDashoffset="-2" />}
            <g className="walk-tail-tip"><path d={tailTip} stroke={outline ? edge : (tabby ? tuft : mix(tail, '#ffffff', .1))} strokeWidth={outline ? 18 : 14.4} strokeLinecap="round" /></g>
          </g>
          {leg(94, 'nf', 'front', false, outline)}
          {leg(129, 'nb', 'back', false, outline)}
          <path d={torso} {...paint(outline, url('coat'))} />
        </g>)}
        {/* Lay the fur over the continuous back and chest. The same clipping
            edge keeps the markings inside the silhouette throughout a stride. */}
        <g clipPath={url('torso-clip')}>
          {coatName === 'calico' && <>
            <path d="M107 96H137C135 101 140 110 131 116C119 124 106 113 107 96Z" fill={coat.patchA} />
            <path d="M149 108C135 111 133 119 138 127Q142 136 155 137V112Z" fill={coat.patchB} />
          </>}
          {tabby && <path d="M111 101Q119 110 117 120Q123 114 120 102ZM124 101Q131 110 128 119Q136 112 132 101ZM137 103Q143 111 141 118Q147 114 145 106Z" fill={coat.marks} />}
          <path d="M72 110Q103 111 102 125C101 131 99 135 95 137L97 134Q93 137 90 137C100 143 118 140 134 143L134 148H72Z" fill={url('belly')} />
          <path d={torso} fill={url('torso-form')} />
          <path d={torso} fill={url('neck')} />
          {/* Shoulder and thigh contours follow the two near legs. */}
          <path d="M103 126Q110 131 104 140M135 122C125 124 121 135 127 141" stroke={contour} strokeOpacity=".33" strokeWidth="1.55" strokeLinecap="round" />
          <path d="M117 108Q136 103 143 114" stroke="#fff" strokeOpacity=".28" strokeWidth="2.4" strokeLinecap="round" />
          <path d="M139 118C151 129 143 142 135 146Q157 144 155 122Z" fill={contour} fillOpacity=".15" />
        </g>
      </g></g>}

      {/* Leave room for the chest above the paws. Keep this lift in sync
          with zoneAt in petTouch.ts. The collar follows the head in flight. */}
      <g className="cat-front"><g transform="translate(0 -7)">
      {/* The head turns toward the cursor (outer group) and acts out habits (inner group).
          Ears sit behind it; each is wrapped so CSS can rotate it without overriding
          the mirror transform. */}
      <g className="cat-head-gaze"><g className="cat-head">
      <g className="cat-ear cat-ear-left">{ear(leftEar)}</g>
      <g className="cat-ear cat-ear-right"><g transform="translate(180 0) scale(-1 1)">{ear(rightEar)}</g></g>

      <path d={head} fill={url('head')} />
      {coatName === 'calico' && <g>
        <path d="M49 96C48 76 61 60 81 56C87 65 84 77 76 81C65 81 64 95 49 96Z" fill={coat.patchA} />
        <path d="M100 56C118 59 132 73 131 94C117 95 117 83 106 80Q94 73 100 56Z" fill={coat.patchB} />
      </g>}
      {tabby && <path d="M77 57Q77 67 85 74L82 56ZM87 56Q88 70 90 77Q93 68 93 56ZM98 56L95 74Q102 68 103 57ZM50 87Q57 89 61 96Q55 95 49 92ZM49 97Q56 97 61 102Q55 102 48 100ZM130 87Q123 89 119 96Q125 95 131 92ZM131 97Q124 97 119 102Q125 102 132 100Z" fill={coat.marks} />}
      <path d={head} fill={url('head-form')} />
      <path d={head} {...line} />
      <path d="M52 88Q54 71 70 63M110 63Q124 71 127 83" stroke="#FFF7E9" strokeWidth="1.65" strokeLinecap="round" opacity={dark ? .24 : .34} />
      <g className="cat-face">
      {coatName === 'tuxedo'
        ? <path d="M68 111C69 105 76 105 81 101C88 96 85 86 90 78C96 87 92 96 99 101C104 105 111 105 112 111C112 119 100 125 90 125C80 125 68 119 68 111Z" fill={coat.belly} />
        : coatName === 'siamese'
          ? <ellipse cx="90" cy="102" rx="36" ry="24" fill={url('mask')} />
          : <path d="M70 111C70 104 79 100 84 100Q90 94 96 100C101 100 110 104 110 111C110 120 100 124 90 124C80 124 70 120 70 111Z" fill={url('muzzle')} />}

      <ellipse cx="63" cy="108" rx="7.5" ry="4.4" fill={url('blush')} />
      <ellipse cx="117" cy="108" rx="7.5" ry="4.4" fill={url('blush')} />
      {alive && <>
      <g className="cat-blush-strong" stroke="#F0607A" strokeWidth="1.2" strokeLinecap="round">
        <ellipse cx="63" cy="108" rx="8.5" ry="5" fill="#FF7A93" fillOpacity=".4" stroke="none" /><ellipse cx="117" cy="108" rx="8.5" ry="5" fill="#FF7A93" fillOpacity=".4" stroke="none" />
        <path d="M59 110.4L61 105.6M63 110.4L65 105.6M67 110.4L69 105.6M111 110.4L113 105.6M115 110.4L117 105.6M119 110.4L121 105.6" />
      </g>
      </>}
      <path d="M67 79Q71 74 76 78Q72 77 67 79ZM113 79Q109 74 104 78Q108 77 113 79Z" fill={dark ? tuft : contour} opacity=".64" />
      <g className="pet-eyes">{eye(73, 'left')}{eye(107, 'right')}</g>
      <path className="cat-eyes-closed" d="M65 95Q74 101 83 95M97 95Q106 101 115 95" stroke={lids} strokeWidth="2.4" strokeLinecap="round" />
      {alive && <>
      <path className="cat-eyes-happy" d="M66 97Q74 88 82 97M98 97Q106 88 114 97" stroke={lids} strokeWidth="2.4" strokeLinecap="round" />
      <path className="cat-eyes-squeeze" d="M67.5 89.5L79 94.5L67.5 99.5M112.5 89.5L101 94.5L112.5 99.5" stroke={lids} strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />
      </>}
      <path d="M86 106C86 104.1 94 104.1 94 106C94 107.5 91.4 110 90 110C88.6 110 86 107.5 86 106Z" fill={url('nose')} />
      <ellipse cx="88.6" cy="106.2" rx="1.3" ry=".75" fill="#fff" fillOpacity=".55" />
      {/* The tongue tucks under the mouth line, so a blep or a lick comes out of the mouth. */}
      {alive && <>
      <g className="cat-tongue">
        <path d="M87.4 114.6Q90 112.4 92.6 114.6C92.9 116.9 91.8 118.6 90 118.6C88.2 118.6 87.1 116.9 87.4 114.6Z" fill={url('tongue')} />
        <path d="M87.4 114.6C87.1 116.9 88.2 118.6 90 118.6C91.8 118.6 92.9 116.9 92.6 114.6" stroke="#C9606F" strokeWidth=".8" strokeLinecap="round" />
        <path d="M90 115.2V116.9" stroke="#C9606F" strokeOpacity=".7" strokeWidth=".6" strokeLinecap="round" />
        <ellipse cx="88.9" cy="116.4" rx=".7" ry=".9" fill="#fff" fillOpacity=".4" />
      </g>
      </>}
      <path className="pet-mouth" d="M90 109.7V112.3M83 113C84.4 115.6 88.2 115.8 90 112.3C91.8 115.8 95.6 115.6 97 113" stroke={mouthLine} strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
      <path className="pet-speaking-mouth" d="M86 113C88 112 92 112 94 113C94 118 92 120 90 120C88 120 86 118 86 113Z" fill="#7A3B4A" />
      {alive && <>
      <path className="cat-frown" d="M85 116Q90 112 95 116" stroke={mouthLine} strokeWidth="1.7" strokeLinecap="round" />
      <g className="cat-yawn"><ellipse cx="90" cy="117" rx="5.2" ry="6.8" fill="#7A3B4A" /><ellipse cx="90" cy="120.6" rx="3.2" ry="2.4" fill="#F08A98" /><path d="M86.4 111.6L87.5 114.4L88.6 111ZM93.6 111.6L92.5 114.4L91.4 111Z" fill="#fff" /></g>
      <path className="cat-wink" d="M97 95Q106 100.5 115 95" stroke={lids} strokeWidth="2.6" strokeLinecap="round" />
      <path className="cat-smile" d="M83.5 112C85 119.5 95 119.5 96.5 112C93 113.6 87 113.6 83.5 112Z" fill="#7A3B4A" stroke={mouthLine} strokeWidth="1.4" strokeLinejoin="round" />
      </>}
      <path d="M74 109h.1M78 111h.1M74 114h.1M106 109h-.1M102 111h-.1M106 114h-.1" stroke={coat.whisker} strokeWidth="1.5" strokeLinecap="round" opacity=".5" />
      <path d="M67 109Q52 104 37 106M68 113Q54 110 45 113M69 116Q57 118 50 124M113 109Q128 104 143 106M112 113Q126 110 135 113M111 116Q123 118 130 124" stroke={coat.whisker} strokeWidth="1.15" strokeLinecap="round" strokeOpacity=".86" />
      </g>

      {look.accessory === 'bow' && <g transform="rotate(18 117 58) translate(117 58) scale(1.25) translate(-117 -58)" stroke="#000" strokeOpacity=".2" strokeWidth="1.1" strokeLinejoin="round">
        <path d="M117 58C111 51 105 53 106 59C107 65 113 63 117 58Z" fill={accent} />
        <path d="M117 58C123 51 129 53 128 59C127 65 121 63 117 58Z" fill={accent} />
        <path d="M113.5 56.4C111 54.6 108.6 55 108.2 57.4M120.5 56.4C123 54.6 125.4 55 125.8 57.4" stroke="#fff" strokeOpacity=".4" strokeWidth="1" strokeLinecap="round" />
        <path d="M115 60L112 68M119 60L122 68" stroke={accent} strokeOpacity="1" strokeWidth="2.4" strokeLinecap="round" />
        <circle cx="117" cy="58" r="3.2" fill={mix(accent, '#1D1720', .12)} />
      </g>}
      {look.accessory === 'hat' && <g transform="rotate(-10 90 60) translate(90 61) scale(1.35) translate(-90 -61)" stroke="#fff" strokeOpacity=".35" strokeWidth=".9">
        <path d="M80 60V44C80 42.5 81.5 41 83 41H97C98.5 41 100 42.5 100 44V60Z" fill="#3A3245" />
        <rect x="80" y="53" width="20" height="4" fill={accent} stroke="none" />
        <ellipse cx="90" cy="60.5" rx="16" ry="3.6" fill="#3A3245" />
        <path d="M83.5 45V51" stroke="#fff" strokeOpacity=".25" strokeWidth="1.6" strokeLinecap="round" />
      </g>}
      {look.accessory === 'flowers' && <g>
        <path d="M71 65L73 63M83 59L85 59M96 59L98 59M108 63L110 65" stroke="#7FB069" strokeWidth="3" strokeLinecap="round" />
        {flowers.map(([x, y], index) => <g key={index}>
          {[0, 72, 144, 216, 288].map(angle => <circle key={angle} cx={x + 2.9 * Math.cos(angle * Math.PI / 180)} cy={y + 2.9 * Math.sin(angle * Math.PI / 180)} r="2.6" fill={[accent, '#FF9FB5', '#FFFFFF'][index % 3]} stroke="#000" strokeOpacity=".08" strokeWidth=".6" />)}
          <circle cx={x} cy={y} r="1.8" fill="#FFD45C" />
        </g>)}
      </g>}
      {alive && <>
      {/* Feelings that sit on the head: a cross little vein, a nervous drop, a sigh's puff. */}
      <path className="cat-emote cat-emote-vein" d="M107 64.5Q110.5 64.5 110.5 61M113.5 61Q113.5 64.5 117 64.5M117 67.5Q113.5 67.5 113.5 71M110.5 71Q110.5 67.5 107 67.5" stroke="#E5484D" strokeWidth="2" strokeLinecap="round" />
      <g className="cat-emote cat-emote-sweat"><path d="M133 68C135.6 71.6 137.4 74.4 137.4 76.6A4.4 4.4 0 0 1 128.6 76.6C128.6 74.4 130.4 71.6 133 68Z" fill="#9AD8F5" stroke="#4A9CC9" strokeWidth=".9" /><ellipse cx="131.4" cy="76" rx="1" ry="1.6" fill="#fff" fillOpacity=".8" /></g>
      <g className="cat-emote cat-emote-puff" fill="#fff" fillOpacity=".92" stroke="#1D1720" strokeOpacity=".14" strokeWidth=".8"><circle cx="54" cy="123" r="3.6" /><circle cx="49.4" cy="121" r="2.6" /><circle cx="58.4" cy="120.4" r="2.2" /></g>
      </>}
      </g>

      {/* A fluffy ruff spills over the chin; a collar or bandana covers it. It belongs to
          the seated chest, so it fades out with the seated body. */}
      <g className="cat-ruff">
        <path d="M72 124Q90 130 108 124Q107 131 101 134L101 131Q97 136 90 138Q83 136 79 131L79 134Q73 131 72 124Z" fill={url('ruff')} />
      </g>

      {look.accessory === 'bell' && <g className="cat-neckwear">
        <path d="M67 121Q90 133 113 121" stroke={coat.outline} strokeOpacity=".7" strokeWidth="7" strokeLinecap="round" />
        <path d="M67 121Q90 133 113 121" stroke={accent} strokeWidth="4.6" strokeLinecap="round" />
        <path d="M70 120.6Q90 130.6 110 120.6" stroke="#fff" strokeOpacity=".3" strokeWidth="1.2" strokeLinecap="round" />
        <circle cx="90" cy="130.5" r="5" fill={url('bell')} stroke="#B5891F" strokeWidth="1.2" />
        <path d="M87 130Q90 131 93 130M90 133V135" stroke="#8A6614" strokeWidth="1" strokeLinecap="round" />
        <circle cx="90" cy="132.6" r="1.2" fill="#8A5614" />
        <circle cx="88.4" cy="128.8" r="1.2" fill="#fff" fillOpacity=".8" />
      </g>}
      {look.accessory === 'bandana' && <g className="cat-neckwear" strokeLinejoin="round" strokeLinecap="round">
        <path d="M107 125Q117 119 124 122Q119 131 111 130Q119 131 119 139Q109 138 106 129Z" fill={url('cloth')} stroke={mix(accent, ink, .42)} strokeWidth="1.2" />
        <path d="M66 121Q90 131 114 121L109 129Q102 141 92 147Q90 148 88 147Q78 142 71 129Z" fill={url('cloth')} stroke={mix(accent, ink, .44)} strokeWidth="1.4" />
        <path d="M68 122Q90 131 112 122L110 127Q90 135 70 127Z" fill={mix(accent, ink, .17)} />
        <path d="M72 127Q90 134 108 127" stroke="#FFF3D6" strokeOpacity=".63" strokeWidth="1.3" />
        <path d="M78 133Q84 141 90 144Q96 141 102 133" stroke="#FFF7D9" strokeWidth="1.1" strokeDasharray="2 3" opacity=".85" />
        <path d={star(90, 136, 4.6)} fill="#FFF7D9" />
      </g>}
      </g></g></g>
      {alive && <>
      {/* Rotate the whole foreleg from the shoulder. The pads only show
          when the kitten turns its paw outwards to wave. */}
      <g className="cat-groom-paw">
        <path d="M98 134Q104 123 113 133C116 141 114 148 111 154L96 154Q94 144 98 134Z" fill={url('body')} />
        <path d="M98 134Q94 144 96 154M113 133Q117 144 111 154" stroke={legEdge} strokeWidth="1.8" strokeLinecap="round" />
        <path d="M96 151C92 153 92 161 98 163Q103 165 108 163C115 162 116 153 111 151C108 148 99 148 96 151Z" fill={url('paw')} stroke={legEdge} strokeWidth="1.8" />
        <path d="M100 163Q99 161 101 159M107 163Q108 161 106 159" stroke={coat.outline} strokeWidth="1.3" strokeLinecap="round" strokeOpacity=".65" />
        <g className="cat-pads" fill="#F5929F">
          <path d="M99 154C99 151 107 151 107 154C107 157 104 158 103 158C102 158 99 157 99 154Z" />
          <circle cx="97.7" cy="157.8" r="1.5" /><circle cx="103" cy="160.3" r="1.65" /><circle cx="108.3" cy="157.8" r="1.5" />
        </g>
      </g>
      </>}
    </g>
    {alive && <>
    {/* A ball of wool in the accent colour, beside the front paw. The cat bats it while
        playing (the `bat` habit); a loose strand runs back to the paw. */}
    <g className="cat-yarn">
      <ellipse className="cat-yarn-shadow" cx="38" cy="166" rx="12" ry="2.8" fill={url('shadow')} />
      <path className="cat-yarn-strand" d="M47 162C54 168 61 167 66 162C68 160 70 159 72 160" stroke={accent} strokeWidth="1.6" strokeLinecap="round" />
      <g className="cat-yarn-ball">
        <circle cx="38" cy="155" r="11" fill={url('yarn')} />
        <g stroke={mix(accent, ink, .48)} strokeWidth="1.25" strokeLinecap="round" opacity=".8">
          <path d="M28 151Q33 144 44 147M27 155Q33 146 47 150M28 159Q34 150 48 153" />
          <path d="M28 159Q36 160 42 153M30 162Q40 162 46 153M34 165Q43 164 49 155" />
          <path d="M34 145Q33 150 38 155M38 144Q37 149 42 153M41 145Q41 148 46 151" />
        </g>
        <path d="M29 157Q35 150 45 151M31 160Q37 160 43 154" stroke="#FFE9CE" strokeOpacity=".8" strokeWidth="1.1" strokeLinecap="round" />
        <circle cx="38" cy="155" r="11" stroke={mix(accent, ink, .5)} strokeWidth="1.4" />
      </g>
    </g>
    {/* Fur parting under a stroke; placed and turned by usePetLife.ts. */}
    {alive && <g className="cat-ruffle" stroke={coat.outline} strokeOpacity=".5" strokeWidth="1.1" strokeLinecap="round"><path d="M-6 -3.4Q0 -5.4 6 -3.4M-7 0Q0 -2 7 0M-5 3.4Q0 1.4 5 3.4" /></g>}
    <g className="cat-hearts" fill={url('heart')}>{[[124, 68], [137, 54], [113, 50]].map(([x, y], index) => <g key={index} transform={`translate(${x} ${y})`}><g className="cat-heart" style={{ animationDelay: `${index * .28}s` }}><path d="M0 3C-1.5 0-6-.5-6 3C-6 6.5-1.5 8.5 0 10C1.5 8.5 6 6.5 6 3C6-.5 1.5 0 0 3Z" /><ellipse cx="-3.2" cy="2.6" rx="1.3" ry=".9" fill="#fff" fillOpacity=".6" /></g></g>)}</g>
    <g className="cat-ask"><path d="M146 18H166C171 18 174 21 174 26V34C174 39 171 42 166 42H155L149 48L150 42H146C141 42 138 39 138 34V26C138 21 141 18 146 18Z" fill="#FFFDF8" stroke={coat.outline} strokeOpacity=".45" strokeWidth="1.2" strokeLinejoin="round" /><path className="cat-ask-heart" d="M156 27C154.4 24 149.5 24.4 149.5 28.4C149.5 32 154 34.6 156 36.4C158 34.6 162.5 32 162.5 28.4C162.5 24.4 157.6 24 156 27Z" fill={url('heart')} /></g>
    </>}
    <g className="cat-zzz" fill="#8C7FA6" stroke="#fff" strokeOpacity=".7" strokeWidth="2.4" strokeLinejoin="round" paintOrder="stroke" fontFamily="-apple-system, system-ui, sans-serif" fontWeight="800"><text x="128" y="60" fontSize="12">z</text><text x="137" y="48" fontSize="9">z</text><text x="144" y="38" fontSize="7">z</text></g>
    {alive && <>
    {/* Feelings that pop up beside the head: surprise, a question, delight. */}
    <g className="cat-emote cat-emote-alert" fill="#FF9F43" stroke="#fff" strokeOpacity=".8" strokeWidth="2" paintOrder="stroke">
      <path d="M139.6 28.5C139.6 26.6 144.4 26.6 144.4 28.5L143.6 41C143.5 42.4 140.5 42.4 140.4 41Z" /><circle cx="142" cy="46.6" r="2.7" />
      <path d="M133.4 29.6L136 32.4M150.6 29.6L148 32.4M131.6 38.6H135" stroke="#FF9F43" strokeOpacity="1" strokeWidth="1.6" strokeLinecap="round" />
    </g>
    <g className="cat-emote cat-emote-question" fill="#8C7FA6" stroke="#fff" strokeOpacity=".75" strokeWidth="2.4" strokeLinejoin="round" paintOrder="stroke" fontFamily="-apple-system, system-ui, sans-serif" fontWeight="800"><text x="135" y="48" fontSize="22">?</text></g>
    <g className="cat-emote cat-emote-sparkle" fill="#FFD45C" stroke="#fff" strokeOpacity=".7" strokeWidth="1" strokeLinejoin="round" paintOrder="stroke">{[[140, 50, 5.5], [151, 36, 3.6], [38, 56, 4.4]].map(([x, y, r], index) => <path key={index} className="cat-sparkle" style={{ animationDelay: `${index * .22}s` }} d={star(x, y, r)} />)}</g>
    </>}
  </svg>;
}
