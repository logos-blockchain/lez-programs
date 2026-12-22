cmake_minimum_required(VERSION 3.21)

if(CMAKE_SOURCE_DIR STREQUAL CMAKE_CURRENT_SOURCE_DIR)
    project(LogosWallet LANGUAGES CXX)
    include(CTest)
endif()

option(LOGOS_WALLET_BUILD_QML "Build the Logos.Wallet QML module" ON)
option(LOGOS_WALLET_BUILD_ACCESS "Build the generated-SDK wallet adapter" ON)
set(LOGOS_WALLET_GENERATED_DIR "" CACHE PATH "Path to generated Logos SDK sources")

if(LOGOS_WALLET_BUILD_ACCESS
   AND NOT EXISTS "${LOGOS_WALLET_GENERATED_DIR}/logos_sdk.h"
   AND NOT EXISTS "${LOGOS_WALLET_GENERATED_DIR}/include/logos_sdk.h")
    message(FATAL_ERROR
        "logos_wallet_access requires logos_sdk.h; set LOGOS_WALLET_GENERATED_DIR"
    )
endif()

find_package(Qt6 6.8 REQUIRED COMPONENTS Core)
qt_standard_project_setup()
if(LOGOS_WALLET_BUILD_ACCESS OR BUILD_TESTING)
    find_package(Qt6 6.8 REQUIRED COMPONENTS Network)
endif()

if(LOGOS_WALLET_BUILD_ACCESS OR (BUILD_TESTING AND LOGOS_WALLET_IDL_DECODER_LIBRARY))
    if(NOT LOGOS_WALLET_IDL_DECODER_LIBRARY)
        # Older standalone builds cached an empty path, which skips discovery.
        unset(LOGOS_WALLET_IDL_DECODER_LIBRARY CACHE)
        find_library(LOGOS_WALLET_IDL_DECODER_LIBRARY
            NAMES wallet_idl_decoder
            HINTS "$ENV{LOGOS_EXT_ROOT_WALLET_IDL_DECODER}/lib" "${CMAKE_SOURCE_DIR}/lib"
            DOC "wallet_idl_decoder library required by logos_wallet_access"
        )
    endif()
    if(NOT LOGOS_WALLET_IDL_DECODER_INCLUDE_DIR)
        find_path(LOGOS_WALLET_IDL_DECODER_INCLUDE_DIR
            NAMES wallet_idl_decoder.h
            HINTS
                "$ENV{LOGOS_EXT_ROOT_WALLET_IDL_DECODER}/include"
                "${CMAKE_SOURCE_DIR}/include"
                "${CMAKE_SOURCE_DIR}/lib"
                "${CMAKE_CURRENT_SOURCE_DIR}/../../../tools/wallet-idl-decoder/include"
        )
    endif()
    if(NOT LOGOS_WALLET_IDL_DECODER_LIBRARY
       OR NOT LOGOS_WALLET_IDL_DECODER_INCLUDE_DIR)
        message(FATAL_ERROR
            "logos_wallet_access requires wallet_idl_decoder library and headers"
        )
    endif()
    qt_add_library(logos_wallet_decoder STATIC src/WalletIdlDecoder.h src/WalletIdlDecoder.cpp)
    set_target_properties(logos_wallet_decoder PROPERTIES POSITION_INDEPENDENT_CODE ON)
    target_compile_features(logos_wallet_decoder PUBLIC cxx_std_17)
    target_include_directories(logos_wallet_decoder
        PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/src"
        PRIVATE "${LOGOS_WALLET_IDL_DECODER_INCLUDE_DIR}"
    )
    target_link_libraries(logos_wallet_decoder PUBLIC Qt6::Core PRIVATE "${LOGOS_WALLET_IDL_DECODER_LIBRARY}")
endif()

if(LOGOS_WALLET_BUILD_ACCESS)
    qt_add_library(logos_wallet_access STATIC
        src/WalletProvider.h
        src/WalletProvider.cpp
        src/LogosWalletProvider.h
        src/LogosWalletProvider.cpp
        src/WalletAccountModel.h
        src/WalletAccountModel.cpp
        src/WalletController.h
        src/WalletController.cpp
        src/SequencerNetworkContext.h
        src/SequencerNetworkContext.cpp
        src/SequencerNetworkSettings.h
        src/SequencerNetworkSettings.cpp
        src/SequencerIdentityProbe.h
        src/SequencerIdentityProbe.cpp
        src/WalletPortfolioService.h
        src/WalletPortfolioService.cpp
    )
    set_target_properties(logos_wallet_access PROPERTIES
        POSITION_INDEPENDENT_CODE ON
    )
    target_compile_features(logos_wallet_access PUBLIC cxx_std_17)
    target_include_directories(logos_wallet_access
        PUBLIC
            "$<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/src>"
        PRIVATE
            "${LOGOS_WALLET_GENERATED_DIR}"
            "${LOGOS_WALLET_GENERATED_DIR}/include"
    )
    target_link_libraries(logos_wallet_access
        PUBLIC Qt6::Core
        PRIVATE Qt6::Network logos_wallet_decoder
    )
    qt_add_resources(logos_wallet_access logos_wallet_access_network_data
        PREFIX "/wallet"
        FILES
            config/networks.json
    )
endif()

if(LOGOS_WALLET_BUILD_QML)
    find_package(Qt6 6.8 REQUIRED COMPONENTS Qml Quick QuickControls2)
    qt_policy(SET QTP0004 NEW)

    set(wallet_qml_output_dir "${CMAKE_CURRENT_BINARY_DIR}/qml/Logos/Wallet")
    set(wallet_internal_qml
        qml/internal/WalletIconButton.qml
        qml/internal/AccountDelegate.qml
        qml/internal/CreateAccountDialog.qml
        qml/internal/CreateWalletDialog.qml
        qml/internal/WalletMessageDialog.qml
    )
    set(wallet_public_qml
        qml/WalletControl.qml
        qml/ProgramAccountSelector.qml
        qml/TransactionConfirmationDialog.qml
        qml/SubmittedTransaction.qml
    )
    set(wallet_icons
        qml/internal/icons/account.svg
        qml/internal/icons/back.svg
        qml/internal/icons/checkmark.svg
        qml/internal/icons/copy.svg
        qml/internal/icons/power.svg
    )
    foreach(qml_file IN LISTS wallet_public_qml wallet_internal_qml)
        get_filename_component(qml_name "${qml_file}" NAME)
        set_source_files_properties("${qml_file}" PROPERTIES QT_RESOURCE_ALIAS "${qml_name}")
    endforeach()
    foreach(icon IN LISTS wallet_icons)
        get_filename_component(icon_name "${icon}" NAME)
        set_source_files_properties("${icon}" PROPERTIES QT_RESOURCE_ALIAS "icons/${icon_name}")
    endforeach()
    set_source_files_properties(${wallet_internal_qml} PROPERTIES QT_QML_INTERNAL_TYPE TRUE)

    qt_add_library(logos_wallet_qml SHARED)
    qt_add_qml_module(logos_wallet_qml
        URI Logos.Wallet
        VERSION 1.0
        RESOURCE_PREFIX /qt/qml
        OUTPUT_DIRECTORY "${wallet_qml_output_dir}"
        TYPEINFO plugins.qmltypes
        QML_FILES
            ${wallet_public_qml}
            ${wallet_internal_qml}
        RESOURCES
            ${wallet_icons}
    )
    target_link_libraries(logos_wallet_qml PRIVATE
        Qt6::Core
        Qt6::Qml
        Qt6::Quick
        Qt6::QuickControls2
    )
    # Resolve the sibling liblogos_wallet_qml.dylib/.so next to the plugin.
    # macOS dyld does not expand the ELF "$ORIGIN" token — it uses @loader_path.
    if(APPLE)
        set(wallet_qml_rpath "@loader_path")
    else()
        set(wallet_qml_rpath "$ORIGIN")
    endif()
    set_target_properties(logos_wallet_qml logos_wallet_qmlplugin PROPERTIES
        LIBRARY_OUTPUT_DIRECTORY "${wallet_qml_output_dir}"
        RUNTIME_OUTPUT_DIRECTORY "${wallet_qml_output_dir}"
        BUILD_WITH_INSTALL_RPATH ON
        INSTALL_RPATH "${wallet_qml_rpath}"
    )

    set(wallet_qml_install_dir "lib/qml/Logos/Wallet")
    install(TARGETS logos_wallet_qml logos_wallet_qmlplugin
        LIBRARY DESTINATION "${wallet_qml_install_dir}"
        RUNTIME DESTINATION "${wallet_qml_install_dir}"
    )
    install(FILES
        "${wallet_qml_output_dir}/qmldir"
        "${wallet_qml_output_dir}/plugins.qmltypes"
        DESTINATION "${wallet_qml_install_dir}"
        OPTIONAL
    )
endif()

if(BUILD_TESTING)
    find_package(Qt6 6.8 REQUIRED COMPONENTS Test)

    qt_add_executable(logos_wallet_access_test
        tests/cpp/LogosWalletProviderTest.cpp
        src/WalletProvider.cpp
        src/LogosWalletProvider.cpp
        src/WalletAccountModel.cpp
        src/WalletAccountModel.h
        src/WalletController.cpp
        src/WalletController.h
    )
    target_compile_features(logos_wallet_access_test PRIVATE cxx_std_17)
    target_include_directories(logos_wallet_access_test PRIVATE
        tests/cpp/fixtures
        tests/support
        src
    )
    target_link_libraries(logos_wallet_access_test PRIVATE
        Qt6::Core
        Qt6::Network
        Qt6::Test
    )
    add_test(NAME logos_wallet_access COMMAND logos_wallet_access_test)

    qt_add_executable(logos_wallet_actor_test
        tests/cpp/LogosWalletActorTest.cpp
        src/WalletProvider.cpp
        src/LogosWalletProvider.cpp
    )
    target_compile_features(logos_wallet_actor_test PRIVATE cxx_std_17)
    target_include_directories(logos_wallet_actor_test PRIVATE tests/cpp/fixtures src)
    target_link_libraries(logos_wallet_actor_test PRIVATE Qt6::Core Qt6::Network Qt6::Test)
    add_test(NAME logos_wallet_actor COMMAND logos_wallet_actor_test)

    if(TARGET logos_wallet_decoder)
        qt_add_executable(logos_wallet_idl_decoder_link_test
            tests/cpp/WalletIdlDecoderLinkTest.cpp
        )
        target_compile_features(logos_wallet_idl_decoder_link_test PRIVATE cxx_std_17)
        target_compile_definitions(logos_wallet_idl_decoder_link_test PRIVATE
            TOKEN_IDL_PATH="${CMAKE_CURRENT_SOURCE_DIR}/../../../artifacts/token-idl.json"
        )
        target_link_libraries(logos_wallet_idl_decoder_link_test PRIVATE
            Qt6::Core
            Qt6::Test
            logos_wallet_decoder
        )
        add_test(NAME logos_wallet_idl_decoder_link
                 COMMAND logos_wallet_idl_decoder_link_test)
    endif()

    function(wallet_service_test name)
        qt_add_executable(logos_wallet_${name}_test ${ARGN})
        target_compile_features(logos_wallet_${name}_test PRIVATE cxx_std_17)
        target_include_directories(logos_wallet_${name}_test PRIVATE src)
        target_link_libraries(logos_wallet_${name}_test PRIVATE Qt6::Core Qt6::Test)
        add_test(NAME logos_wallet_${name} COMMAND logos_wallet_${name}_test)
    endfunction()

    wallet_service_test(sequencer_network_context
        tests/cpp/SequencerNetworkContextTest.cpp
        src/SequencerNetworkContext.cpp
    )
    wallet_service_test(sequencer_network_settings
        tests/cpp/SequencerNetworkSettingsTest.cpp
        src/SequencerNetworkContext.cpp
        src/SequencerNetworkSettings.cpp
    )
    qt_add_resources(logos_wallet_sequencer_network_settings_test
        logos_wallet_access_network_data
        PREFIX "/wallet"
        FILES config/networks.json
    )
    wallet_service_test(sequencer_identity_probe
        tests/cpp/SequencerIdentityProbeTest.cpp
        src/SequencerIdentityProbe.cpp
        src/SequencerNetworkContext.cpp
    )
    target_link_libraries(logos_wallet_sequencer_identity_probe_test PRIVATE Qt6::Network)

    wallet_service_test(portfolio_service
        tests/cpp/WalletPortfolioServiceTest.cpp
        src/WalletPortfolioService.cpp
        src/WalletProvider.cpp
    )

    if(LOGOS_WALLET_BUILD_QML)
        find_package(Qt6 6.8 REQUIRED COMPONENTS QuickTest)
        qt_add_executable(logos_wallet_qml_test tests/qml/main.cpp)
        target_compile_definitions(logos_wallet_qml_test PRIVATE
            QUICK_TEST_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/qml"
        )
        target_link_libraries(logos_wallet_qml_test PRIVATE Qt6::QuickTest)
        add_dependencies(logos_wallet_qml_test logos_wallet_qmlplugin)
        add_test(NAME logos_wallet_qml COMMAND logos_wallet_qml_test)
        set_tests_properties(logos_wallet_qml PROPERTIES ENVIRONMENT
            "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software;QML2_IMPORT_PATH=${CMAKE_CURRENT_BINARY_DIR}/qml;QML_IMPORT_PATH=${CMAKE_CURRENT_BINARY_DIR}/qml"
        )

        find_package(Qt6 6.8 QUIET COMPONENTS RemoteObjects)
        if(TARGET Qt6::RemoteObjects)
            # WalletControl against each app's QtRO backend contract (its .rep alone, so an
            # app needn't build for its contract to be checked).
            foreach(contract IN ITEMS amm token)
                if(contract STREQUAL "amm")
                    set(contract_rep "${CMAKE_CURRENT_SOURCE_DIR}/../../amm/src/AmmUiBackend.rep")
                else()
                    set(contract_rep "${CMAKE_CURRENT_SOURCE_DIR}/../../token/src/TokenUiBackend.rep")
                endif()
                set(contract_test "logos_wallet_${contract}_qml_test")
                qt_add_executable(${contract_test} tests/contract_qml/main.cpp)
                qt_add_repc_replicas(${contract_test} "${contract_rep}")
                target_compile_definitions(${contract_test} PRIVATE
                    QUICK_TEST_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/contract_qml"
                )
                if(contract STREQUAL "token")
                    target_compile_definitions(${contract_test} PRIVATE WALLET_CONTRACT_TOKEN)
                endif()
                target_include_directories(${contract_test} PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
                target_link_libraries(${contract_test} PRIVATE
                    Qt6::Qml
                    Qt6::QuickTest
                    Qt6::RemoteObjects
                )
                add_dependencies(${contract_test} logos_wallet_qmlplugin)
                add_test(NAME logos_wallet_${contract}_qml COMMAND ${contract_test})
                set_tests_properties(logos_wallet_${contract}_qml PROPERTIES ENVIRONMENT
                    "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software;QML2_IMPORT_PATH=${CMAKE_CURRENT_BINARY_DIR}/qml;QML_IMPORT_PATH=${CMAKE_CURRENT_BINARY_DIR}/qml"
                )
            endforeach()
        else()
            message(STATUS "Skipping the wallet contract tests: Qt RemoteObjects unavailable")
        endif()
    endif()
endif()
