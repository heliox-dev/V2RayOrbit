include $(TOPDIR)/rules.mk

PKG_NAME:=luci-app-v2rayorbit
PKG_VERSION:=1.0.0
PKG_RELEASE:=1
PKG_LICENSE:=Apache-2.0

include $(INCLUDE_DIR)/package.mk

define Package/luci-app-v2rayorbit
  SECTION:=luci
  CATEGORY:=LuCI
  SUBMENU:=3. Applications
  TITLE:=V2RayOrbit route status
  PKGARCH:=all
  DEPENDS:=+luci-base +v2rayorbit
endef

define Build/Configure
endef
define Build/Compile
endef

define Package/luci-app-v2rayorbit/install
	$(INSTALL_DIR) $(1)/usr/share/luci/menu.d $(1)/usr/share/rpcd/acl.d
	$(INSTALL_DIR) $(1)/www/luci-static/resources/view
	$(INSTALL_DATA) ./files/menu.json $(1)/usr/share/luci/menu.d/luci-app-v2rayorbit.json
	$(INSTALL_DATA) ./files/acl.json $(1)/usr/share/rpcd/acl.d/luci-app-v2rayorbit.json
	$(INSTALL_DATA) ./files/v2rayorbit.js $(1)/www/luci-static/resources/view/
	$(INSTALL_DATA) ./files/v2rayorbit.css $(1)/www/luci-static/resources/view/
endef

define Package/luci-app-v2rayorbit/postinst
#!/bin/sh
[ -z "$${IPKG_INSTROOT}" ] || exit 0
rm -f /tmp/luci-indexcache*
/etc/init.d/rpcd reload || exit 1
endef

Package/luci-app-v2rayorbit/postrm = $(Package/luci-app-v2rayorbit/postinst)

$(eval $(call BuildPackage,luci-app-v2rayorbit))
