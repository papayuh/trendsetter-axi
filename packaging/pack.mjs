// Makes the npm packages from already-built programs and packs them.
//
//   node packaging/pack.mjs <built> <out>
//
// <built>/<rust target>/trend (trend.exe for Windows) must exist for all six
// targets. <out> gets the package folders, the .tgz files and publish-order.txt.
// The Claude package's lockfile holds the hashes of the program packages packed
// here, so publish exactly these .tgz files.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { chmodSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const [built, out] = process.argv.slice(2).map(one => resolve(one))
if (!built || !out) throw new Error('usage: node packaging/pack.mjs <built> <out>')

const TARGETS = [
  ['aarch64-apple-darwin', 'darwin', 'arm64'],
  ['x86_64-apple-darwin', 'darwin', 'x64'],
  ['x86_64-unknown-linux-musl', 'linux', 'x64'],
  ['aarch64-unknown-linux-musl', 'linux', 'arm64'],
  ['armv7-unknown-linux-musleabihf', 'linux', 'arm'],
  ['x86_64-pc-windows-msvc', 'win32', 'x64'],
]

const read = path => readFileSync(join(root, path), 'utf8')
const manifest = JSON.parse(read('plugin/.claude-plugin/plugin.json'))
const version = manifest.version
if (!read('trend/Cargo.toml').includes(`\nversion = "${version}"\n`))
  throw new Error(`trend/Cargo.toml is not at ${version}`)

const common = {
  version,
  license: 'MIT',
  author: 'papayuh',
  repository: { type: 'git', url: 'git+https://github.com/papayuh/trendsetter-cli.git' },
}

rmSync(out, { recursive: true, force: true })
mkdirSync(out, { recursive: true })

const write = (dir, path, text) => {
  mkdirSync(dirname(join(dir, path)), { recursive: true })
  writeFileSync(join(dir, path), text)
}
const copy = (dir, from, to) => cpSync(join(root, from), join(dir, to), { recursive: true })

const order = []
const pack = (name, fill) => {
  const dir = join(out, name)
  mkdirSync(dir, { recursive: true })
  copy(dir, 'LICENSE', 'LICENSE')
  const extra = fill(dir)
  write(dir, 'package.json', JSON.stringify({ name, ...common, ...extra }, null, 2) + '\n')
  const [packed] = JSON.parse(execFileSync('npm', ['pack', '--json', '--pack-destination', out], { cwd: dir, encoding: 'utf8', shell: process.platform === 'win32' }))
  // Claude Code installs the program only if the lockfile is in the package.
  if (existsSync(join(dir, 'npm-shrinkwrap.json')) && !packed.files.some(one => one.path === 'npm-shrinkwrap.json'))
    throw new Error(`${name} was packed without its npm-shrinkwrap.json`)
  order.push(packed.filename)
  return packed.filename
}

const programs = {}
const locked = {}
for (const [target, os, cpu] of TARGETS) {
  const name = `trendsetter-cli-${os}-${cpu}`
  const exe = os === 'win32' ? 'trend.exe' : 'trend'
  const program = join(built, target, exe)
  if (!existsSync(program)) throw new Error(`missing ${program}`)
  const file = pack(name, dir => {
    mkdirSync(join(dir, 'bin'))
    cpSync(program, join(dir, 'bin', exe))
    chmodSync(join(dir, 'bin', exe), 0o755)
    write(dir, 'README.md', `The \`trend\` program for ${os} ${cpu}. Install \`trendsetter-cli\`, not this.\n`)
    return { description: `trend for ${os} ${cpu}`, os: [os], cpu: [cpu], files: ['bin'] }
  })
  programs[name] = version
  locked[`node_modules/${name}`] = {
    version,
    resolved: `https://registry.npmjs.org/${name}/-/${file}`,
    integrity: 'sha512-' + createHash('sha512').update(readFileSync(join(out, file))).digest('base64'),
    cpu: [cpu],
    license: 'MIT',
    optional: true,
    os: [os],
  }
}

const shim = dir => {
  mkdirSync(join(dir, 'bin'), { recursive: true })
  copy(dir, 'packaging/trend.js', 'bin/trend')
  chmodSync(join(dir, 'bin', 'trend'), 0o755)
}

pack('trendsetter-cli', dir => {
  shim(dir)
  copy(dir, 'packaging/cli/README.md', 'README.md')
  return {
    description: 'trend: draw a chart from a data file as terminal text',
    keywords: ['chart', 'terminal', 'cli', 'csv', 'json', 'plot'],
    bin: { trend: 'bin/trend' },
    files: ['bin'],
    optionalDependencies: programs,
  }
})

pack('pi-trendsetter', dir => {
  copy(dir, 'pi/trend.ts', 'trend.ts')
  copy(dir, 'pi/live.ts', 'live.ts')
  copy(dir, 'packaging/pi/README.md', 'README.md')
  copy(dir, 'packaging/pi/CHANGELOG.md', 'CHANGELOG.md')
  return {
    description: 'Terminal charts for Pi: one chart tool, drawn in colour under its call',
    keywords: ['pi-package', 'chart', 'terminal', 'csv', 'json', 'plot'],
    files: ['trend.ts', 'live.ts', 'CHANGELOG.md'],
    pi: {
      extensions: ['./trend.ts'],
      image: 'https://raw.githubusercontent.com/papayuh/trendsetter-cli/main/docs/pi-line.png',
    },
    optionalDependencies: programs,
    peerDependencies: { '@earendil-works/pi-coding-agent': '*', '@earendil-works/pi-tui': '*' },
  }
})

// The Claude Code plugin as npm serves it: the plugin folder, plus the lockfile
// that makes Claude Code fetch the program with it (scripts stay off).
pack('trendsetter-charts', dir => {
  for (const part of ['.claude-plugin/plugin.json', '.claude-plugin/icon.png', 'hooks', 'skills', 'types.d.ts', 'README.md'])
    copy(dir, `plugin/${part}`, part)
  shim(dir)
  const about = { name: 'trendsetter-charts', version }
  const deps = { optionalDependencies: programs }
  write(dir, 'npm-shrinkwrap.json', JSON.stringify({
    ...about,
    lockfileVersion: 3,
    requires: true,
    packages: { '': { ...about, license: 'MIT', ...deps }, ...locked },
  }, null, 2) + '\n')
  return {
    description: manifest.description,
    keywords: ['claude-code-plugin', 'chart', 'terminal'],
    files: ['.claude-plugin', 'bin', 'hooks', 'skills', 'types.d.ts', 'npm-shrinkwrap.json'],
    ...deps,
  }
})

writeFileSync(join(out, 'publish-order.txt'), order.join('\n') + '\n')
console.log(order.join('\n'))
