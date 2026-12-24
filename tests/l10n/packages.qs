# settings: developer=1
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1 PATH=tests/store-curl:/usr/bin:/bin
# copy: tests/fixtures/package-updates .
# generate: tests/l10n_packages.py
# make l10n-check runs this in every language and style with GRIMOIRE_CHECK_FIT=1: the Packages page (Manage apps...,
# Manage widgets...) in the states that have texts of their own: the lists, a package's page and settings, the
# question before one is removed, the trust page, the page that asks for a repository, what Update all did, why an
# update could not be, and the empty lists. It checks only what does not depend on the language.
wait 150
# The apps: one, installed by hand, so there is no repository to ask.
tap library apps
wait 200
tap library apps.manage
wait 200
expect editor.packages is 1 com.example.fixture 1.0.0
expect editor.packages.view is list
shot 01-apps
tap library packages.update-all
wait 200
expect editor.packages.view is list
expect editor.packages.status not is
shot 02-apps-no-repository
tap library packages.row.com.example.fixture
wait 200
expect editor.packages.view is detail
shot 03-app
tap library packages.update
wait 200
expect editor.packages.view is error
shot 04-app-by-hand
tap library packages.back
wait 100
tap library packages.row.com.example.fixture
wait 100
tap library packages.settings
wait 200
expect editor.packages.view is settings
shot 05-app-settings
tap library packages.back
wait 100
tap library packages.remove
wait 200
expect editor.packages.view is remove
shot 06-app-remove
tap library packages.remove-yes
wait 300
expect editor.packages is 0
shot 07-no-apps
tap library packages.close
wait 200
tap library apps.close
wait 200
# The widgets, from a notebook's Widgets popup.
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 300
expect screen is editor
tap panel widgets
wait 200
tap panel widgets.manage
wait 300
expect editor.packages is 1 com.example.timer 1.0.0
shot 08-widgets
# Its update has another author, so Update all leaves it for the owner, and its own page asks.
tap panel packages.update-all
waitfor editor.packages.view is list
expect editor.packages is 1 com.example.timer 1.0.0
expect editor.packages.status not is
shot 09-widgets-asks
tap panel packages.row.com.example.timer
wait 200
shot 10-widget
tap panel packages.update
waitfor editor.packages.view is trust
shot 11-widget-trust
tap panel packages.back
wait 200
tap panel packages.row.com.example.timer
wait 100
tap panel packages.remove
wait 200
expect editor.packages.view is remove
shot 12-widget-remove
tap panel packages.remove-yes
wait 300
expect editor.packages is 0
shot 13-no-widgets
tap panel packages.update-all
wait 200
shot 14-widgets-no-repository
tap panel packages.install
wait 300
expect editor.packages.view is install
shot 15-install
quit
