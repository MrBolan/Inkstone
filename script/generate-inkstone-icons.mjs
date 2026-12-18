// Run with Node and librsvg after changing the SVG master.
import { execFileSync } from 'node:child_process'
import { writeFileSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

process.chdir(fileURLToPath(new URL('../crates/zed/resources/', import.meta.url)))
const source = 'app-icon-inkstone.svg'
const mark = readFileSync(source, 'utf8').match(/<g id="mark">([\s\S]+?)<\/g>/)?.[1]
if (!mark) throw new Error('Missing mark group in ' + source)

function render(size) {
  return execFileSync('rsvg-convert', ['-w', String(size), '-h', String(size), source])
}

writeFileSync('app-icon-inkstone.png', render(512))
writeFileSync('app-icon-inkstone@2x.png', render(1024))
writeFileSync('../../../assets/images/inkstone_logo.svg',
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="165 165 694 694" width="64" height="64">' +
  mark.replaceAll(/fill="#[a-f0-9]+"/gi, 'fill="currentColor"') + '</svg>\n')
writeFileSync('AppIcon.icon/Assets/inkstone.svg',
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="100 100 824 824" width="1024" height="1024">' +
  mark + '</svg>\n')

// A Windows icon directory followed by one PNG per resolution.
const sizes = [16, 24, 32, 48, 64, 128, 256]
const images = sizes.map(render)
const directory = Buffer.alloc(6 + sizes.length * 16)
directory.writeUInt16LE(1, 2)
directory.writeUInt16LE(sizes.length, 4)
let offset = directory.length
for (const [i, size] of sizes.entries()) {
  const entry = 6 + 16 * i
  directory[entry] = directory[entry + 1] = size === 256 ? 0 : size
  directory.writeUInt16LE(1, entry + 4)
  directory.writeUInt16LE(32, entry + 6)
  directory.writeUInt32LE(images[i].length, entry + 8)
  directory.writeUInt32LE(offset, entry + 12)
  offset += images[i].length
}
writeFileSync('windows/app-icon-inkstone.ico', Buffer.concat([directory, ...images]))
