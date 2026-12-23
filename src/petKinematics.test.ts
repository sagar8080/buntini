// @ts-ignore Node 24 supplies this built-in module, browser typings may omit it.
import assert from 'node:assert/strict';
// @ts-ignore Node 24 supplies this built-in module, browser typings may omit it.
import test from 'node:test';
import { isDash, poseAt, walkFraction, type Travel } from './petKinematics.ts';

const near = (actual: number, target: number) => assert.ok(Math.abs(actual - target) < 1e-6, actual + ' ≠ ' + target);
const base = { stage: 'move', started: 0, kind: 'walk', seconds: 2.12, ramp: .12 / 2.12, distance: 190, apex: 0, impact: 0 } as const;
type Pose = ReturnType<typeof poseAt>;

// Project the actual SVG joints back into screen space, independently of
// the solver. This catches sliding, clipped reaches and floating feet.
function ankle(pose: Pose, id: keyof Pose['legs']) {
  const { upper, shin, paw } = pose.legs[id];
  const a = upper * Math.PI / 180, b = (upper + shin) * Math.PI / 180;
  return { x: -14 * Math.sin(a) - 13 * Math.sin(b), y: 14 * Math.cos(a) + 13 * Math.cos(b) + pose.body, tilt: upper + shin + paw };
}

test('the gait follows acceleration, cruise and braking over a full walk', () => {
  near(walkFraction(0, 0), 0);
  near(walkFraction(1, .5), 1);
  near(walkFraction(.05, .1), .0125 / .9);
  near(walkFraction(.5, .1), .5);
  near(walkFraction(.95, .1), 1 - .0125 / .9);
  assert.equal(isDash(base), false);
  assert.equal(isDash({ ...base, distance: 240 }), true);
});

test('planted paws are level and stationary at every size, from sleepy walks to zoomies', () => {
  for (const speed of [40, 55, 95, 120, 165, 285]) {
    for (const width of [76.5, 102, 153]) {
      const move = { ...base, distance: speed * 2 };
      const last = new Map<string, number>();
      const planted = new Set<string>();
      let suspended = 0;
      for (let i = 0; i <= 800; i++) {
        const t = i / 800;
        const pose = poseAt(move, t, width);
        const distance = move.distance * walkFraction(t, move.ramp);
        let contacts = 0;
        for (const id of ['nb', 'nf', 'fb', 'ff'] as const) {
          const paw = ankle(pose, id);
          assert.ok(paw.y <= 27 + 1e-6 && paw.y > 5);
          if (Math.abs(paw.y - 27) > 1e-9 || Math.abs(paw.tilt) > 1e-6) { last.delete(id); continue; }
          const screenX = paw.x * width / 180 - distance;
          if (last.has(id)) near(screenX, last.get(id)!);
          last.set(id, screenX);
          planted.add(id);
          contacts++;
        }
        if (!contacts) suspended++;
      }
      assert.equal(planted.size, 4);
      assert.equal(suspended > 0, speed > 110);
    }
  }
});

test('launch, flight, and landing meet continuously on high and low ledges', () => {
  const prep: Travel = { stage: 'prepare', kind: 'jump', started: 0, seconds: .19 };
  const jump = { ...base, kind: 'jump', ramp: 0, impact: 440 } as const;
  assert.ok(poseAt(prep, .8, 102).body > poseAt(prep, 0, 102).body);
  for (const apex of [.2, .5, .8]) {
    const move = { ...jump, apex };
    const landing = { ...move, stage: 'land' } as const;
    const up = poseAt(move, apex / 2, 102);
    const down = poseAt(move, (apex + 1) / 2, 102);
    assert.ok(up.pitch > 0 && down.pitch < 0);
    assert.ok(ankle(down, 'nf').y > ankle(down, 'nb').y);
    for (const id of ['nb', 'nf', 'fb', 'ff'] as const) {
      near(ankle(poseAt(prep, 1, 102), id).x, ankle(poseAt(move, 0, 102), id).x);
      near(ankle(poseAt(move, 1, 102), id).y, 27);
      near(ankle(poseAt(landing, .25, 102), id).y, 27);
    }
  }
});

test('drops skip the launch and absorb a harder impact with deeper leg flexion', () => {
  const drop = { ...base, kind: 'fall', ramp: 0, distance: 0 } as const;
  for (let i = 0; i <= 20; i++) assert.ok(poseAt(drop, i / 20, 102).pitch <= 0);
  const land = (impact: number, t: number) => poseAt({ ...drop, impact, stage: 'land' }, t, 102);
  assert.ok(land(1500, .25).body > land(300, .25).body);
  near(land(1500, 0).body, land(1500, 1).body);
});
