cmake_minimum_required(VERSION 3.21)

if(CMAKE_SOURCE_DIR STREQUAL CMAKE_CURRENT_SOURCE_DIR)
    project(AmmUiTests LANGUAGES CXX)
    set(CMAKE_CXX_STANDARD 17)
    set(CMAKE_CXX_STANDARD_REQUIRED ON)
    find_package(Qt6 6.8 REQUIRED COMPONENTS Core Network Qml Test)
    qt_standard_project_setup(REQUIRES 6.8)
    include(CTest)
else()
    find_package(Qt6 6.8 REQUIRED COMPONENTS Qml Test)
endif()

function(amm_registry_test name source)
    qt_add_executable(${name}_test
        ${source}
        ../../src/RegistryLoader.cpp
        ../../src/RegistryLoader.h
    )
    target_compile_features(${name}_test PRIVATE cxx_std_17)
    target_include_directories(${name}_test PRIVATE ../../src)
    target_link_libraries(${name}_test PRIVATE
        Qt6::Core
        Qt6::Network
        Qt6::Test
    )
    add_test(NAME ${name} COMMAND ${name}_test)
endfunction()

amm_registry_test(amm_registry_loader RegistryLoaderTest.cpp)
amm_registry_test(amm_registry_status RegistryStatusTest.cpp)

amm_registry_test(amm_legacy_data LegacyDataTest.cpp)
target_sources(amm_legacy_data_test PRIVATE ../../src/LegacyData.cpp ../../src/LegacyData.h)

set(wallet_source_dir "${CMAKE_CURRENT_SOURCE_DIR}/../../../shared/wallet")
qt_add_executable(amm_wallet_polling_test
    WalletPollingTest.cpp
    "${wallet_source_dir}/src/WalletProvider.cpp"
    "${wallet_source_dir}/src/WalletAccountModel.cpp"
    "${wallet_source_dir}/src/WalletAccountModel.h"
    "${wallet_source_dir}/src/WalletController.cpp"
    "${wallet_source_dir}/src/WalletController.h"
)
target_compile_features(amm_wallet_polling_test PRIVATE cxx_std_17)
target_compile_definitions(amm_wallet_polling_test PRIVATE
    AMM_QML_STATE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/../../qml/state"
)
target_include_directories(amm_wallet_polling_test PRIVATE
    "${wallet_source_dir}/src"
    "${wallet_source_dir}/tests/support"
)
target_link_libraries(amm_wallet_polling_test PRIVATE
    Qt6::Core
    Qt6::Network
    Qt6::Qml
    Qt6::Test
)
add_test(NAME amm_wallet_polling COMMAND amm_wallet_polling_test)

qt_add_executable(amm_swap_confirmation_test
    tst_SwapConfirmation.cpp
    ../../src/SwapConfirmation.cpp
    ../../../shared/wallet/src/WalletController.cpp
    ../../../shared/wallet/src/WalletAccountModel.cpp
    ../../../shared/wallet/src/WalletProvider.cpp
)
target_compile_features(amm_swap_confirmation_test PRIVATE cxx_std_17)
target_include_directories(amm_swap_confirmation_test PRIVATE
    ../../src
    ../../../shared/wallet/src
    ../../../shared/wallet/tests/support
)
target_link_libraries(amm_swap_confirmation_test PRIVATE Qt6::Core Qt6::Network Qt6::Test)
add_test(NAME amm_swap_confirmation COMMAND amm_swap_confirmation_test)

add_subdirectory(../portfolio-sync "${CMAKE_CURRENT_BINARY_DIR}/portfolio-sync")
