import { CSSProperties } from "react";
import { Card, CardHeader, CardBody, CardFooter, Button } from '@heroui/react';

interface InstallOptionsProps {
    cardStyle: CSSProperties;
    startInstallation: () => void;
}

export default function InstallOptions({
    cardStyle,
    startInstallation
}: InstallOptionsProps) {

    return (<Card style={cardStyle} className="border-2 border-gray-200 dark:border-gray-700 overflow-hidden">
        <CardHeader className="pb-0 pt-6 px-6 rounded-t-none border-b border-gray-200 dark:border-gray-700">
            <h2 className="text-sm font-bold text-gray-800 dark:text-gray-200 font-minecraft">Installation Options</h2>
        </CardHeader>
        <CardBody className="p-6">
            <div className="mb-4">
                <p className="text-sm text-gray-600 dark:text-gray-400 mb-2">
                    The modpack will be installed to a portable PrismLauncher in your AppData folder.
                </p>
            </div>
        </CardBody>            <CardFooter className="px-6 py-4">
            <Button
                color="primary"
                variant="solid"
                fullWidth={true}
                onPress={startInstallation}
                isDisabled={false}
                className="font-minecraft text-white uppercase tracking-wide py-2 shadow-md text-xs"
            >
                Install Modpack
            </Button>
        </CardFooter>
    </Card>
    );
}