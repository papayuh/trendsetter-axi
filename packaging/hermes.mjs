// Makes the folder that `hermes plugins install` clones: the plugin at its
// root, its font, and the program for every system.
//
//   node packaging/hermes.mjs <built> <out> [os-cpu ...]
//
// <built>/<rust target>/trend (trend.exe for Windows) must exist for all six
// targets, or for the ones named, to try a package on one machine.
import { chmodSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const [built, out, ...only] = process.argv.slice(2)
if (!built || !out) throw new Error('usage: node packaging/hermes.mjs <built> <out> [os-cpu ...]')
if (existsSync(out) && readdirSync(out).some(one => one !== '.git')) throw new Error(`${out} is not empty`)

const TARGETS = {
  'darwin-arm64': 'aarch64-apple-darwin',
  'darwin-x64': 'x86_64-apple-darwin',
  'linux-x64': 'x86_64-unknown-linux-musl',
  'linux-arm64': 'aarch64-unknown-linux-musl',
  'linux-arm': 'armv7-unknown-linux-musleabihf',
  'win32-x64': 'x86_64-pc-windows-msvc',
}

const read = path => readFileSync(join(root, path), 'utf8')
const version = /^version: (.+)$/m.exec(read('hermes/plugin.yaml'))?.[1]
if (!version || !read('trend/Cargo.toml').includes(`\nversion = "${version}"\n`))
  throw new Error(`trend/Cargo.toml is not at ${version}`)

mkdirSync(out, { recursive: true })
for (const one of ['plugin.yaml', '__init__.py', 'trend_adapter.py', 'render.py', 'delivery.py', 'README.md', 'fonts'])
  cpSync(join(root, 'hermes', one), join(out, one), { recursive: true })
cpSync(join(root, 'LICENSE'), join(out, 'LICENSE'))

for (const system of only.length > 0 ? only : Object.keys(TARGETS)) {
  if (!(system in TARGETS)) throw new Error(`no such system: ${system}`)
  const exe = system.startsWith('win32') ? 'trend.exe' : 'trend'
  const program = join(resolve(built), TARGETS[system], exe)
  if (!existsSync(program)) throw new Error(`missing ${program}`)
  mkdirSync(join(out, 'bin', system), { recursive: true })
  cpSync(program, join(out, 'bin', system, exe))
  chmodSync(join(out, 'bin', system, exe), 0o755)
}
console.log(`trendsetter for Hermes ${version} in ${out}`)
