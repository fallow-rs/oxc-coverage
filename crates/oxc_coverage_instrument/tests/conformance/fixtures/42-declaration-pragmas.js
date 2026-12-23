const flags = { on: true };
const isOn = () => flags.on;

// A pragma before the declaration in the head of a loop ignores each
// initializer in it.
for (/* istanbul ignore next */ let index = flags.off ? 1 : 0; index < 1; index++) {
  isOn();
}
for (/* istanbul ignore next */ const { name = 'none' } of [{}]) {
  isOn(name);
}

// A branch with a pragma on each arm has no entry, and the ids of the later
// branches stay the same.
const both = isOn() ? /* istanbul ignore next */ 1 : /* istanbul ignore next */ 2;
const neither = (/* istanbul ignore next */ flags.off) || /* istanbul ignore next */ both;
const counted = isOn() ? neither : both;

globalThis.declarationPragmaResult = [both, neither, counted];
