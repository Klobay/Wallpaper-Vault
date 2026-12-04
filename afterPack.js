const path = require('path');

exports.default = async ctx => {
  if (ctx.electronPlatformName !== 'win32') return;
  const { rcedit } = await import('rcedit');
  const exe = path.join(ctx.appOutDir, ctx.packager.appInfo.productFilename + '.exe');
  const icon = path.join(ctx.packager.projectDir, 'icon.ico');
  await rcedit(exe, { icon });
};
