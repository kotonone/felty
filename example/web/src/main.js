// Assets パッケージは felty.toml の package_prefix と assets_package で解決される
const assetUrl = '/@packages/Example.Assets.pak/hello.txt'

const element = document.querySelector('#asset')
try {
  const response = await fetch(assetUrl)
  element.textContent = response.ok
    ? `Assets package: ${await response.text()}`
    : `Assets package: HTTP ${response.status}`
} catch (error) {
  element.textContent = `Assets package: ${error}`
}
