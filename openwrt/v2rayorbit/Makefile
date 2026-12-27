include $(TOPDIR)/rules.mk

PKG_NAME:=v2rayorbit
# Match Cargo.toml. Prereleases sort before the final version in both package managers.
PKG_VERSION:=0.1.0$(if $(CONFIG_USE_APK),_,~)alpha1
PKG_RELEASE:=1
PKG_LICENSE:=Apache-2.0

include $(INCLUDE_DIR)/package.mk

define Package/v2rayorbit
  SECTION:=net
  CATEGORY:=Network
  TITLE:=Read-only Xray health monitor (alpha)
  DEPENDS:=+xray-core +rpcd +jsonfilter @(aarch64||x86_64||arm)
endef

define Package/v2rayorbit/conffiles
/etc/config/v2rayorbit
/etc/v2rayorbit.json
endef

# rpcd only discovers executable plugins when it starts or reloads.
define Package/v2rayorbit/postinst
#!/bin/sh
[ -n "$${IPKG_INSTROOT}" ] || /etc/init.d/rpcd reload || :
endef

define Package/v2rayorbit/postrm
#!/bin/sh
[ -n "$${IPKG_INSTROOT}" ] || /etc/init.d/rpcd reload || :
endef

# The stage tool records the float ABI of ARM binaries in the directory name.
STAGE:=$(CURDIR)/stage/$(ARCH)$(if $(filter arm,$(ARCH)),$(if $(CONFIG_SOFT_FLOAT),-soft,-hard))

# Use the Rust stage example to prepare a local static binary for this SDK.
# Do not let the SDK strip an already stripped, statically linked executable.
STRIP:=:
RSTRIP:=:
define Build/Prepare
	$(INSTALL_DIR) $(PKG_BUILD_DIR)
	test -s $(STAGE)/v2rayorbit
	$(CP) $(STAGE)/v2rayorbit $(PKG_BUILD_DIR)/
	$(CP) $(CURDIR)/stage/monitor.json $(PKG_BUILD_DIR)/
endef

define Build/Configure
endef
define Build/Compile
endef

define Package/v2rayorbit/install
	$(INSTALL_DIR) $(1)/usr/bin $(1)/etc/init.d $(1)/etc/config $(1)/etc/hotplug.d/iface $(1)/usr/libexec/rpcd
	$(INSTALL_BIN) $(PKG_BUILD_DIR)/v2rayorbit $(1)/usr/bin/v2rayorbit
	$(INSTALL_BIN) ./files/init $(1)/etc/init.d/v2rayorbit
	$(INSTALL_DATA) ./files/config $(1)/etc/config/v2rayorbit
	$(INSTALL_DATA) $(PKG_BUILD_DIR)/monitor.json $(1)/etc/v2rayorbit.json
	$(INSTALL_DATA) ./files/iface $(1)/etc/hotplug.d/iface/96-v2rayorbit
	$(INSTALL_BIN) ./files/rpc $(1)/usr/libexec/rpcd/v2rayorbit
endef

$(eval $(call BuildPackage,v2rayorbit))
