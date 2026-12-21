/** Logical points and seconds come from world.rs. Joint distances below are in
 * the cat's 180-unit viewBox. No timers run while the cat is at rest. */
export type Motion = {
  kind: 'walk' | 'jump' | 'fall';
  seconds: number;
  distance: number;
  ramp: number;
  apex: number;
  impact: number;
};
export type Travel = { started: number } & (
  | { stage: 'prepare'; kind: 'walk' | 'jump'; seconds: number }
  | ({ stage: 'move' | 'land' } & Motion)
);
export const preparation = { walk: .11, jump: .19 };
export const settling = .32;

const unit = (x: number) => Math.max(0, Math.min(1, x));
const ease = (x: number) => unit(x) ** 2 * (3 - 2 * unit(x));
const mix = (a: number, b: number, t: number) => a + (b - a) * t;
const tau = 2 * Math.PI;

/** Integral of the native window's trapezoidal velocity profile, including braking. */
export function walkFraction(t: number, ramp: number) {
  if (t < ramp) return t * t / (2 * ramp * (1 - ramp));
  if (t > 1 - ramp) return 1 - (1 - t) ** 2 / (2 * ramp * (1 - ramp));
  return (t - ramp / 2) / (1 - ramp);
}

const legs = ['nb', 'nf', 'fb', 'ff'] as const;
type Leg = typeof legs[number];
type Joint = { upper: number; shin: number; paw: number };
type Pose = {
  body: number; pitch: number; head: number; nod: number; tail: number; tip: number;
  legs: Record<Leg, Joint>;
};

// Two links of length 14 and 13, exactly as drawn in Cat.tsx. Elbows bend
// backwards and knees forwards. Counter-rotate the paw so the sole stays flat.
function reach(front: boolean, x: number, y: number, toe = 0): Joint {
  const bend = Math.acos(Math.max(-1, Math.min(1, (x * x + y * y - 365) / 364))) * (front ? 1 : -1);
  const aim = -Math.atan2(x, y) - Math.atan2(13 * Math.sin(bend), 14 + 13 * Math.cos(bend));
  const upper = aim * 360 / tau, shin = bend * 360 / tau;
  return { upper, shin, paw: toe - upper - shin };
}

function limbs(place: (front: boolean, far: boolean, index: number) => Joint): Pose['legs'] {
  return { nb: place(false, false, 0), nf: place(true, false, 1),
    fb: place(false, true, 2), ff: place(true, true, 3) };
}

export function isDash(move: Travel) {
  return move.stage === 'move' && move.kind === 'walk' && move.distance / (move.seconds * (1 - move.ramp)) > 110;
}

function gait(units: number, dash: boolean): Pose {
  // Four evenly spaced footfalls at a walk. At a gallop the hind pair
  // pushes off together, followed by a brief suspension and the fore pair.
  const stride = dash ? 92 : 44, stance = dash ? .25 : .54;
  const cycle = units / stride;
  const beat = tau * (cycle * 2 - (dash ? .38 : .35));
  const body = (dash ? 5 : 4) + (dash ? 1.85 : .95) * Math.cos(beat);
  const swing = tau * cycle / (dash ? 4 : 2);
  return {
    body, pitch: 0, head: body * .54 + .55 * Math.cos(beat - .8),
    nod: (dash ? -3 : 0) + 1.3 * Math.cos(beat - .9),
    tail: (dash ? 6 : -4) + 7 * Math.sin(swing), tip: 14 * Math.sin(swing - 1.1),
    legs: limbs((front, far, index) => {
      const offset = dash ? (front ? .5 : 0) + (far ? .09 : 0) : index / 4;
      const phase = (cycle + 1 - offset) % 1;
      // Positive x points towards the tail in both orientations. During
      // stance each point of travel is cancelled by one point at the ankle.
      const lift = unit((phase - stance) / (1 - stance));
      const x = stride * (Math.min(phase, stance) - stance / 2 - stance * ease(lift));
      const height = (dash ? 11 : 7) * Math.sin(Math.PI * lift) ** 2;
      return reach(front, x, 27 - body - height, 20 * Math.sin(tau * lift));
    }),
  };
}

/** The crouch and the recoil flex the legs under a fixed contact line. */
export function restingPose(bend = 0): Pose {
  const body = 4 + bend * 8;
  return {
    body, pitch: 0, head: 2 + bend * 11, nod: -5 * bend, tail: -4 + bend * 9, tip: -12 * bend,
    legs: limbs(front => reach(front, front ? -4 : 4, 27 - body)),
  };
}

export function poseAt(move: Travel, progress: number, width: number): Pose {
  const t = unit(progress);
  if (move.stage === 'prepare') return restingPose(move.kind === 'jump' ? ease(t / .8) * (1 - ease((t - .8) / .2)) : 0);
  if (move.stage === 'land') {
    const weight = .28 + .72 * unit(move.impact / 1550);
    const compression = ease(t / .25) - ease((t - .25) / .5) - .10 * Math.sin(Math.PI * unit((t - .65) / .35));
    return restingPose(weight * compression);
  }
  if (move.kind === 'walk') {
    const points = move.distance * walkFraction(t, move.ramp);
    return gait(points * 180 / width, isDash(move));
  }

  // Launch, gather, then reach for contact. Time the turn at the actual apex,
  // which is late on the way up to a ledge and early when jumping down.
  const drop = move.kind === 'fall';
  const push = drop ? 0 : Math.sin(Math.PI * unit(t / Math.max(move.apex, .18)));
  const down = ease((t - move.apex) / Math.max(.01, 1 - move.apex));
  const tuck = (drop ? 1 : ease((t / Math.max(.18, move.apex) - .42) / .58)) * (1 - down);
  const dive = Math.sin(Math.PI * down);
  const body = 4 - 5 * push - 2 * tuck;
  return {
    body, pitch: 14 * push - 9 * dive, head: 2 - 10 * push + 4 * dive,
    nod: 10 * push - 9 * dive, tail: -4 + 10 * push - 13 * dive, tip: -17 * push + 16 * dive,
    legs: limbs((front, far) => {
      const spread = far ? .73 : 1;
      const extension = spread * (front ? -14 * push - 9 * dive : 16 * push + 7 * dive);
      const x = (front ? -4 : 4) + extension;
      const fold = front ? 7 * tuck + 2 * dive : 12 * tuck + 7 * dive;
      const y = mix(23, front ? 17 : 17.5, push) - fold + (far ? 0 : 2 * tuck);
      return reach(front, x, y, (front ? 1 : -1) * (push * 20 + tuck * 13));
    }),
  };
}

/** Cache the duplicate outline and fill groups once, outside the frame loop. */
export function bindPose(root: Element, facing: -1 | 1) {
  const group = (selector: string) => {
    const nodes = root.querySelectorAll<SVGElement>(selector);
    return (transform: string) => nodes.forEach(node => { node.style.transform = transform; });
  };
  const body = group('.cat-walkbody'), head = group('.cat-head-gaze');
  const tail = group('.walk-tail'), tip = group('.walk-tail-tip');
  const joints = legs.map(id => ({
    id, upper: group('.leg-' + id), shin: group('.leg-' + id + ' .walk-shin'), paw: group('.leg-' + id + ' .walk-paw'),
  }));
  const rotate = (degrees: number) => 'rotate(' + degrees.toFixed(2) + 'deg)';
  const offset = (y: number) => 'translateY(' + y.toFixed(2) + 'px) ';
  return (pose: Pose | null) => {
    body(pose ? offset(pose.body) + rotate(pose.pitch) : '');
    head(pose ? offset(pose.head) + rotate(-facing * pose.nod) : '');
    tail(pose ? rotate(pose.tail) : '');
    tip(pose ? rotate(pose.tip) : '');
    for (const joint of joints) {
      const angles = pose?.legs[joint.id];
      joint.upper(angles ? rotate(angles.upper) : '');
      joint.shin(angles ? rotate(angles.shin) : '');
      joint.paw(angles ? rotate(angles.paw) : '');
    }
  };
}
