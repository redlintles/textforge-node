/** Platforms with a published addon; each needs a CI runner. ts/loader.cts lists the same packages. */
export const platforms = [
  {name:'textforge-node-linux-x64-gnu', os:'linux', cpu:'x64', libc:'glibc'},
  {name:'textforge-node-win32-x64-msvc', os:'win32', cpu:'x64'},
  {name:'textforge-node-darwin-arm64', os:'darwin', cpu:'arm64'},
];
