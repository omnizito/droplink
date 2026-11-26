# Run after Tauri's ios init, from the repository root.
require 'yaml'
require 'fileutils'
require 'pathname'
root = Pathname('src-tauri/gen/apple')
file = root + 'project.yml'
project = YAML.load_file(file, aliases: true)
name, app = project.fetch('targets').find { |_, target| target['type'] == 'application' }
abort 'Missing iOS application target' unless app
id = project.fetch('settingGroups').fetch('app').fetch('base').fetch('PRODUCT_BUNDLE_IDENTIFIER')
native = {'path'=>'../../../platform/ios/DropLinkNative.swift'}
app.fetch('sources') << native unless app.fetch('sources').include?(native)
share = root+'Share'
FileUtils.mkdir_p(share)

group = {'com.apple.security.application-groups'=>['group.'+id]}
app.fetch('entitlements')['properties'] = group
app.fetch('dependencies') << {'target'=>'DropLinkShare'} unless app.fetch('dependencies').include?({'target'=>'DropLinkShare'})
app.fetch('info').fetch('properties').merge!({'NSCameraUsageDescription'=>'Scan a DropLink connection code.', 'NSLocalNetworkUsageDescription'=>'Discover devices and transfer files on this network.', 'NSBonjourServices'=>['_droplink._udp'], 'UIFileSharingEnabled'=>true, 'LSSupportsOpeningDocumentsInPlace'=>true})
project['targets']['DropLinkShare'] = {
 'type'=>'app-extension','platform'=>'iOS','sources'=>[{'path'=>'../../../platform/ios/ShareViewController.swift'}],
 'settings'=>{'base'=>{'PRODUCT_BUNDLE_IDENTIFIER'=>id+'.share','SKIP_INSTALL'=>'YES','SWIFT_VERSION'=>'5.0','APPLICATION_EXTENSION_API_ONLY'=>'YES'}},
 'entitlements'=>{'path'=>'Share/Share.entitlements','properties'=>group},
 'info'=>{'path'=>'Share/Info.plist','properties'=>{'CFBundleDisplayName'=>'DropLink','CFBundleVersion'=>app['info']['properties']['CFBundleVersion'],'CFBundleShortVersionString'=>app['info']['properties']['CFBundleShortVersionString'],'NSExtension'=>{'NSExtensionPointIdentifier'=>'com.apple.share-services','NSExtensionPrincipalClass'=>'$(PRODUCT_MODULE_NAME).ShareViewController','NSExtensionAttributes'=>{'NSExtensionActivationRule'=>{'NSExtensionActivationSupportsFileWithMaxCount'=>100,'NSExtensionActivationSupportsImageWithMaxCount'=>100,'NSExtensionActivationSupportsMovieWithMaxCount'=>100}}}}}
}
File.write(file, YAML.dump(project))
Dir.chdir(root) { system('xcodegen','generate',exception:true) } unless ARGV.include?('--spec-only')
